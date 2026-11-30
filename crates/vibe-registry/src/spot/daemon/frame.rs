//! Bounded JSON lines. Authenticate the server before sending session data to a reused port.
use super::protocol::*;
use crate::spot::transport::TelegramError;
use serde::{Serialize, de::DeserializeOwned};
use std::io::{BufRead, Read, Write};
pub(super) fn error() -> TelegramError {
    TelegramError::Internal("invalid local daemon protocol".into())
}
pub(super) fn random<const N: usize>() -> Result<String, TelegramError> {
    let mut b = [0; N];
    getrandom::fill(&mut b).map_err(|_| error())?;
    Ok(b.iter().map(|n| format!("{n:02x}")).collect())
}
pub(super) fn read<T: DeserializeOwned>(
    r: &mut impl BufRead,
    limit: usize,
) -> Result<T, TelegramError> {
    let mut bytes = Vec::new();
    r.take(limit as u64 + 1)
        .read_until(b'\n', &mut bytes)
        .map_err(|_| TelegramError::Disconnected)?;
    if bytes.len() > limit || bytes.last() != Some(&b'\n') {
        return Err(error());
    }
    serde_json::from_slice(&bytes).map_err(|_| error())
}
pub(super) fn write<T: Serialize>(w: &mut impl Write, v: &T) -> Result<(), TelegramError> {
    let b = serde_json::to_vec(v).map_err(|_| error())?;
    if b.len() >= MAX_FRAME_BYTES {
        return Err(error());
    }
    w.write_all(&b)
        .and_then(|_| w.write_all(b"\n"))
        .and_then(|_| w.flush())
        .map_err(|_| TelegramError::Disconnected)
}
pub(super) fn proof(secret: &str, nonce: &str) -> Vec<u8> {
    ring::hmac::sign(
        &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes()),
        nonce.as_bytes(),
    )
    .as_ref()
    .to_vec()
}
pub(super) fn verify(secret: &str, nonce: &str, proof: &[u8]) -> Result<(), TelegramError> {
    ring::hmac::verify(
        &ring::hmac::Key::new(ring::hmac::HMAC_SHA256, secret.as_bytes()),
        nonce.as_bytes(),
        proof,
    )
    .map_err(|_| error())
}
