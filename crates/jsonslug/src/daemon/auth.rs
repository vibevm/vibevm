//! Domain-separated mutual proof before application dispatch.
specmark::scope!("spec://org.vibevm.core/vibevm/common/PROP-074#JSONSLUG-ENGINE");
use super::{
    frame::{self, PRE},
    protocol::{SCHEMA, VERSION},
    state::State,
};
use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::{
    net::TcpStream,
    time::{Duration, Instant},
};
pub(super) fn hex(b: &[u8]) -> String {
    const H: &[u8] = b"0123456789abcdef";
    b.iter()
        .flat_map(|x| [H[(x >> 4) as usize] as char, H[(x & 15) as usize] as char])
        .collect()
}
pub(super) fn valid(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
pub(super) fn random() -> Result<String> {
    let mut b = [0; 32];
    getrandom::fill(&mut b).map_err(|_| Error::Invalid("OS randomness unavailable"))?;
    Ok(hex(&b))
}
fn mac(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut k = [0; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key))
    } else {
        k[..key.len()].copy_from_slice(key)
    }
    let inner = Sha256::new()
        .chain_update(k.map(|v| v ^ 0x36))
        .chain_update(msg)
        .finalize();
    Sha256::new()
        .chain_update(k.map(|v| v ^ 0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}
fn proof(st: &State, role: &str, c: &str, s: &str) -> Result<String> {
    if !valid(c) || !valid(s) || !valid(&st.token) {
        return Err(Error::Authentication);
    }
    let mut k = [0; 32];
    for (i, byte) in k.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&st.token[2 * i..2 * i + 2], 16)
            .map_err(|_| Error::Authentication)?
    }
    Ok(hex(&mac(
        &k,
        format!(
            "jsonslug:{role}:{VERSION}:{SCHEMA}:{}:{c}:{s}",
            st.instance_id
        )
        .as_bytes(),
    )))
}
fn verify(a: &str, b: &str) -> Result<()> {
    if !valid(b)
        || a.bytes()
            .zip(b.bytes())
            .fold(0, |acc, (x, y)| acc | std::hint::black_box(x ^ y))
            != 0
    {
        return Err(Error::Authentication);
    }
    Ok(())
}
pub(super) fn client(sock: &mut TcpStream, st: &State) -> Result<()> {
    let end = Instant::now() + Duration::from_secs(2);
    let c = random()?;
    frame::write(sock, &(VERSION, SCHEMA, &c), PRE, end)?;
    let (s, p): (String, String) = frame::read(sock, PRE, end)?;
    verify(&proof(st, "server", &c, &s)?, &p)?;
    frame::write(sock, &proof(st, "client", &c, &s)?, PRE, end)?;
    let p: String = frame::read(sock, PRE, end)?;
    verify(&proof(st, "accepted", &c, &s)?, &p)
}
pub(super) fn server(sock: &mut TcpStream, st: &State) -> Result<()> {
    let end = Instant::now() + Duration::from_secs(2);
    let (v, schema, c): (u32, u32, String) = frame::read(sock, PRE, end)?;
    if v != VERSION || schema != SCHEMA {
        return Err(Error::Protocol);
    }
    let s = random()?;
    frame::write(sock, &(&s, proof(st, "server", &c, &s)?), PRE, end)?;
    let p: String = frame::read(sock, PRE, end)?;
    verify(&proof(st, "client", &c, &s)?, &p)?;
    frame::write(sock, &proof(st, "accepted", &c, &s)?, PRE, end)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn jsl3_rfc4231() {
        assert_eq!(
            hex(&mac(&[0x0b; 20], b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }
}
