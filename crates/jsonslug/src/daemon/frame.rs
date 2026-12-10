//! Bounded JSON frames with absolute deadlines, including slow partial transfers.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use crate::{Error, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    io::{ErrorKind, Read, Write},
    net::TcpStream,
    time::Instant,
};
pub(super) const PRE: usize = 1024;
pub(super) const APP: usize = 16 << 20;
fn remaining(end: Instant) -> std::io::Result<std::time::Duration> {
    end.checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| ErrorKind::TimedOut.into())
}
fn exact(s: &mut TcpStream, mut dest: &mut [u8], end: Instant) -> Result<()> {
    while !dest.is_empty() {
        s.set_read_timeout(Some(remaining(end)?))?;
        let n = s.read(dest)?;
        if n == 0 {
            return Err(std::io::Error::from(ErrorKind::UnexpectedEof).into());
        }
        dest = &mut dest[n..];
    }
    Ok(())
}
pub(super) fn read<T: DeserializeOwned>(s: &mut TcpStream, cap: usize, end: Instant) -> Result<T> {
    let mut h = [0; 4];
    exact(s, &mut h, end)?;
    let n = u32::from_be_bytes(h) as usize;
    if n > cap {
        return Err(Error::Limit("IPC frame"));
    }
    let mut b = vec![0; n];
    exact(s, &mut b, end)?;
    serde_json::from_slice(&b).map_err(|_| Error::Invalid("invalid IPC frame"))
}
pub(super) fn encode(v: &impl Serialize, cap: usize) -> Result<Vec<u8>> {
    let b = serde_json::to_vec(v)?;
    if b.len() > cap {
        return Err(Error::Limit("IPC frame"));
    }
    Ok(b)
}
pub(super) fn send(s: &mut TcpStream, b: &[u8], end: Instant) -> Result<()> {
    let h = (b.len() as u32).to_be_bytes();
    for mut p in [&h[..], b] {
        while !p.is_empty() {
            s.set_write_timeout(Some(remaining(end)?))?;
            let n = s.write(p)?;
            if n == 0 {
                return Err(std::io::Error::from(ErrorKind::WriteZero).into());
            }
            p = &p[n..]
        }
    }
    Ok(())
}
pub(super) fn write(s: &mut TcpStream, v: &impl Serialize, cap: usize, end: Instant) -> Result<()> {
    send(s, &encode(v, cap)?, end)
}
