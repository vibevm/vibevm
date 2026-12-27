#![deny(unsafe_code)]
//! Only endpoints hold an authenticated cipher. The relay sees a length and opaque bytes.
use super::{Refusal, random, ssh::Reconnect};
pub const MAX_PAYLOAD: usize = 1024 * 1024;
const HEADER: usize = 42;
const TAG: usize = 16;
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Direction {
    ToHost,
    ToClient,
}
#[derive(Clone, Copy)]
#[repr(u8)]
pub enum Kind {
    Text,
    Binary,
}
/// Endpoint adapter for the workspace AEAD implementation. Establish must verify
/// the host signature over both ephemeral keys, transport binding and challenge,
/// authenticate the device inside the tunnel, and derive fresh directional keys.
/// No unauthenticated or plaintext adapter is provided.
pub trait Exchange {
    type Channel: Cipher;
    fn establish(
        self,
        host_pin: [u8; 32],
        relay_id: [u8; 32],
        challenge: [u8; 32],
        proof: &[u8],
    ) -> Result<([u8; 32], Self::Channel), Refusal>;
}
pub trait Cipher {
    /// Use directional keys and the header counter as nonce. Append a 16-byte tag.
    fn seal(&mut self, header: &[u8], plain: &[u8]) -> Result<Vec<u8>, Refusal>;
    /// Authenticate the entire header and ciphertext before returning any bytes.
    fn open(&mut self, header: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, Refusal>;
}
pub struct Handshake {
    pin: [u8; 32],
    relay_id: [u8; 32],
    challenge: [u8; 32],
    start: u64,
}
impl Handshake {
    pub fn begin(pin: [u8; 32], relay_id: [u8; 32], now: u64) -> Result<Self, Refusal> {
        Ok(Self {
            pin,
            relay_id,
            challenge: random()?,
            start: now,
        })
    }
    pub fn challenge(&self) -> [u8; 32] {
        self.challenge
    }
    pub fn finish<E: Exchange>(
        self,
        exchange: E,
        proof: &[u8],
        now: u64,
        send: Direction,
    ) -> Result<Session<E::Channel>, Refusal> {
        if now.checked_sub(self.start).is_none_or(|t| t >= 15) {
            return Err(Refusal::Expired);
        }
        if proof.is_empty() || proof.len() > 4096 {
            return Err(Refusal::Invalid);
        }
        let (id, cipher) = exchange.establish(self.pin, self.relay_id, self.challenge, proof)?;
        Ok(Session {
            id,
            cipher,
            send,
            tx: 0,
            rx: 0,
            closed: false,
        })
    }
}
pub struct Session<C> {
    id: [u8; 32],
    cipher: C,
    send: Direction,
    tx: u64,
    rx: u64,
    closed: bool,
}
impl<C: Cipher> Session<C> {
    fn header(&self, kind: Kind, outbound: bool) -> [u8; HEADER] {
        let mut h = [0; HEADER];
        h[..32].copy_from_slice(&self.id);
        h[32] = self.send as u8 ^ u8::from(!outbound);
        h[33] = kind as u8;
        h[34..].copy_from_slice(&if outbound { self.tx } else { self.rx }.to_be_bytes());
        h
    }
    pub fn encode(&mut self, kind: Kind, data: &[u8]) -> Result<Vec<u8>, Refusal> {
        if self.closed {
            return Err(Refusal::Closed);
        }
        self.closed = true;
        if data.len() > MAX_PAYLOAD {
            return Err(Refusal::Invalid);
        }
        let header = self.header(kind, true);
        let sealed = self.cipher.seal(&header, data)?;
        if sealed.len() != data.len() + TAG {
            return Err(Refusal::Invalid);
        }
        self.tx = self.tx.checked_add(1).ok_or(Refusal::Closed)?;
        let mut frame = ((HEADER + sealed.len()) as u32).to_be_bytes().to_vec();
        frame.extend(header);
        frame.extend(sealed);
        self.closed = false;
        Ok(frame)
    }
    pub fn decode(&mut self, kind: Kind, frame: &[u8]) -> Result<Vec<u8>, Refusal> {
        if self.closed {
            return Err(Refusal::Closed);
        }
        self.closed = true;
        let (header, sealed) = opaque(frame)?.split_at(HEADER);
        if header != self.header(kind, false) {
            return Err(Refusal::Unverified);
        }
        let plain = self.cipher.open(header, sealed)?;
        if plain.len() + TAG != sealed.len() {
            return Err(Refusal::Invalid);
        }
        self.rx = self.rx.checked_add(1).ok_or(Refusal::Closed)?;
        self.closed = false;
        Ok(plain)
    }
}
fn opaque(frame: &[u8]) -> Result<&[u8], Refusal> {
    if !(4 + HEADER + TAG..=4 + HEADER + TAG + MAX_PAYLOAD).contains(&frame.len())
        || frame[..4] != ((frame.len() - 4) as u32).to_be_bytes()
    {
        return Err(Refusal::Invalid);
    }
    Ok(&frame[4..])
}
/// Host-issued single-use ticket, scoped to one admitted data leg.
pub struct Ticket {
    token: [u8; 32],
    issued: u64,
}
impl Ticket {
    pub fn issue(now: u64) -> Result<Self, Refusal> {
        Ok(Self {
            token: random()?,
            issued: now,
        })
    }
    pub fn token(&self) -> &[u8; 32] {
        &self.token
    }
    pub fn connect(self, presented: &[u8; 32], now: u64) -> Result<Splice, Refusal> {
        use subtle::ConstantTimeEq;
        if now.checked_sub(self.issued).is_none_or(|t| t >= 30) {
            return Err(Refusal::Expired);
        }
        if !bool::from(self.token.ct_eq(presented)) {
            return Err(Refusal::Denied);
        }
        Ok(Splice { closed: false })
    }
}
pub struct Splice {
    closed: bool,
}
impl Splice {
    pub fn forward<'a>(&mut self, frame: &'a [u8]) -> Result<&'a [u8], Refusal> {
        if self.closed {
            return Err(Refusal::Closed);
        }
        self.closed = true;
        opaque(frame)?;
        self.closed = false;
        Ok(frame)
    }
    pub fn close(&mut self) {
        self.closed = true
    }
}
#[derive(Default)]
pub struct Backoff(Reconnect);
impl Backoff {
    pub fn retry_later(&mut self) -> Option<u64> {
        self.0.dropped();
        self.0.delay_secs()
    }
    pub fn refused(&mut self) {
        self.0.stop()
    }
    pub fn established(&mut self) {
        self.0.connected()
    }
}
