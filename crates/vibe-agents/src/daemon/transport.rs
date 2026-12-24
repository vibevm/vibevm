#![deny(unsafe_code)]
use serde_json::{Value, json};
use std::{
    collections::VecDeque,
    io::{self, BufRead, Read, Write},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
const MAX: usize = 16 * 1024 * 1024;
const BAD: io::ErrorKind = io::ErrorKind::InvalidData;
pub fn line(reader: &mut impl BufRead, limit: usize) -> io::Result<Value> {
    let mut buf = Vec::new();
    reader
        .take(limit.min(MAX) as u64 + 1)
        .read_until(b'\n', &mut buf)?;
    if buf.len() > limit || buf.pop() != Some(b'\n') {
        return Err(BAD.into());
    }
    Ok(serde_json::from_slice(&buf)?)
}
pub fn hello<'a>(
    msg: &'a Value,
    token: &str,
    known: impl FnOnce(&str) -> bool,
) -> Result<(&'a str, &'a str, bool), &'static str> {
    if msg["type"] != "hello" {
        return Err("Expected hello");
    }
    if msg["version"] != 1 {
        return Err("Protocol version mismatch");
    }
    if token.is_empty()
        || !bool::from(
            token
                .as_bytes()
                .ct_eq(msg["token"].as_str().unwrap_or_default().as_bytes()),
        )
    {
        return Err("Invalid token");
    }
    let id = msg["clientId"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 128)
        .ok_or("Invalid client")?;
    let role = msg["role"].as_str().ok_or("Invalid role")?;
    match role {
        "control" => (),
        "stream" | "helper-relay" => {
            if !known(id) {
                return Err("Invalid client");
            }
        }
        _ => return Err("Invalid role"),
    }
    Ok((
        id,
        role,
        role == "stream" && msg["frame_mode"] == "vibe-frames-v1",
    ))
}
const JSON: u8 = 0x11;
const TEXT_CHUNK: u8 = 0x12;
pub fn frame(out: &mut impl Write, meta: &Value, text: Option<&str>) -> io::Result<()> {
    let m = serde_json::to_vec(meta)?;
    let (kind, len) = match text {
        Some(s) if m.len() <= 65535 => (TEXT_CHUNK, 4 + s.len() + m.len()),
        Some(_) => return Err(BAD.into()),
        None => (JSON, m.len()),
    };
    if len > MAX {
        return Err(BAD.into());
    }
    out.write_all(b"VS")?;
    out.write_all(&[1, kind])?;
    out.write_all(&(len as u32).to_le_bytes())?;
    if let Some(s) = text {
        out.write_all(&(s.len() as u32).to_le_bytes())?;
        out.write_all(s.as_bytes())?;
    }
    out.write_all(&m)
}
pub fn read_frame(reader: &mut impl Read) -> io::Result<(Value, Option<String>)> {
    let mut header = [0; 8];
    reader.read_exact(&mut header)?;
    let len = u32::from_le_bytes(header[4..].try_into().unwrap()) as usize;
    if len > MAX || &header[..3] != b"VS\x01" || !matches!(header[3], JSON | TEXT_CHUNK) {
        return Err(BAD.into());
    }
    let mut b = vec![0; len];
    reader.read_exact(&mut b)?;
    if header[3] == JSON {
        return Ok((serde_json::from_slice(&b)?, None));
    }
    let (prefix, body) = b.split_at_checked(4).ok_or(BAD)?;
    let n = u32::from_le_bytes(prefix.try_into().unwrap()) as usize;
    let (text, meta) = body.split_at_checked(n).ok_or(BAD)?;
    if meta.len() > 65535 {
        return Err(BAD.into());
    }
    Ok((
        serde_json::from_slice(meta)?,
        Some(std::str::from_utf8(text).map_err(|_| BAD)?.to_owned()),
    ))
}
#[test]
fn stream_wire() {
    let mut b = vec![];
    frame(&mut b, &json!(1), None).unwrap();
    assert_eq!(b, b"VS\x01\x11\x01\0\0\x001");
    assert_eq!(read_frame(&mut &b[..]).unwrap(), (json!(1), None));
    b.clear();
    frame(&mut b, &json!(1), Some("x")).unwrap();
    assert_eq!(b, b"VS\x01\x12\x06\0\0\0\x01\0\0\0x1");
    for i in [0, 2, 3, 7, 8, 11, 12] {
        b[i] ^= 255;
        assert!(read_frame(&mut &b[..]).is_err());
        b[i] ^= 255;
    }
    let large = json!(" ".repeat(65534));
    assert!(frame(&mut b, &large, Some("")).is_err());
    b[4..8].copy_from_slice(&65541u32.to_le_bytes());
    b.truncate(13);
    b.extend(serde_json::to_vec(&large).unwrap());
    assert!(read_frame(&mut &b[..]).is_err());
}
pub fn request(
    id: &str,
    kind: &str,
    mut payload: Value,
    timeout: u64,
    grace: u64,
) -> io::Result<Value> {
    if kind == "open_or_attach" {
        payload
            .as_object_mut()
            .ok_or(BAD)?
            .insert("deadline_ms".into(), timeout.saturating_add(grace).into());
    }
    Ok(json!({"id":id,"type":kind,"payload":payload}))
}
#[derive(Default)]
pub struct Queue {
    bytes: VecDeque<u8>,
    paused: Option<Instant>,
    shedding: bool,
    tight: bool,
}
impl Queue {
    /// Feed terminal parsing before this lossy client projection.
    pub fn push(&mut self, chunk: &[u8], now: Instant, aggregate: usize) -> bool {
        if aggregate >= 4 * 1024 * 1024 {
            self.tight = true
        } else if aggregate <= 1024 * 1024 {
            self.tight = false
        }
        let high = if self.tight { 65536 } else { 262144 };
        if self
            .paused
            .is_some_and(|t| now.saturating_duration_since(t) >= Duration::from_secs(60))
        {
            self.shedding = true;
            self.paused = None
        }
        if !self.shedding && self.paused.is_some() {
            return false;
        }
        if chunk.len() > high {
            return false;
        }
        self.bytes.extend(chunk);
        if self.shedding {
            self.bytes.drain(..self.bytes.len().saturating_sub(high));
        } else if self.bytes.len() >= high {
            self.paused = Some(now)
        }
        true
    }
    pub fn paused(&self) -> bool {
        self.paused.is_some()
    }
    pub fn flush(&mut self, out: &mut impl Write, now: Instant) -> io::Result<usize> {
        let front = self.bytes.as_slices().0;
        if front.is_empty() {
            return Ok(0);
        }
        let n = out.write(&front[..front.len().min(65536)])?;
        self.bytes.drain(..n);
        if n != 0 {
            self.shedding = false;
            if self.bytes.len() <= if self.tight { 32768 } else { 131072 } {
                self.paused = None
            } else if self.paused() {
                self.paused = Some(now)
            }
        }
        Ok(n)
    }
}
#[test]
fn paired() {
    let mut b=br#"{"type":"hello","role":"stream","version":1,"token":"t","clientId":"c","frame_mode":"vibe-frames-v1"}
"#.to_vec();
    let meta = json!({"type":"data"});
    frame(&mut b, &meta, Some("界")).unwrap();
    let mut input = &b[..];
    let msg = line(&mut input, 512).unwrap();
    assert!(hello(&msg, "wrong", |_| true).is_err());
    assert!(hello(&msg, "t", |_| false).is_err());
    assert!(hello(&msg, "t", |_| true).unwrap().2);
    assert_eq!(read_frame(&mut input).unwrap(), (meta, Some("界".into())));
    let mut q = Queue::default();
    let now = Instant::now();
    assert!(q.push(&vec![0; 262144], now, 0));
    assert!(q.paused());
    assert!(q.push(b"end", now + Duration::from_secs(60), 0));
    assert!(!q.paused())
}
