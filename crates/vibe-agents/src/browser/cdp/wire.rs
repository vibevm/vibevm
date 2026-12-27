#![deny(unsafe_code)]
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    io::{self, Read, Write},
    net::{Shutdown, TcpStream},
    time::Duration,
};

// RFC 6455 fixes SHA-1 (not SHA-256) for this public, fixed-size challenge.
fn accept_key(key: &str) -> String {
    let mut block = [0u8; 128];
    block[..24].copy_from_slice(key.as_bytes());
    block[24..60].copy_from_slice(b"258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    block[60] = 128;
    block[120..].copy_from_slice(&480u64.to_be_bytes());
    let mut h = [
        0x67452301u32,
        0xefcdab89,
        0x98badcfe,
        0x10325476,
        0xc3d2e1f0,
    ];
    for chunk in block.chunks_exact(64) {
        let mut words = [0u32; 80];
        for (out, bytes) in words.iter_mut().zip(chunk.chunks_exact(4)) {
            *out = u32::from_be_bytes(bytes.try_into().unwrap());
        }
        for i in 16..80 {
            words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, w) in words.into_iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5a827999),
                20..=39 => (b ^ c ^ d, 0x6ed9eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
                _ => (b ^ c ^ d, 0xca62c1d6),
            };
            [a, b, c, d, e] = [
                a.rotate_left(5)
                    .wrapping_add(f)
                    .wrapping_add(e)
                    .wrapping_add(k)
                    .wrapping_add(w),
                a,
                b.rotate_left(30),
                c,
                d,
            ];
        }
        for (v, x) in h.iter_mut().zip([a, b, c, d, e]) {
            *v = v.wrapping_add(x);
        }
    }
    STANDARD.encode(h.map(u32::to_be_bytes).concat())
}

pub struct Client {
    socket: TcpStream,
    generation: u64,
    page: String,
    address: std::net::SocketAddr,
}
impl Drop for Proxy {
    fn drop(&mut self) {
        self.disconnect();
    }
}
impl Proxy {
    pub(super) fn disconnect(&mut self) {
        if let Some(old) = self.active.take() {
            let _ = old.shutdown(Shutdown::Both);
        }
    }
}
fn respond(mut s: TcpStream, status: &str, body: &str) -> io::Result<Option<Client>> {
    write!(
        s,
        "HTTP/1.1 {status}\r\nConnection: close\r\nCache-Control: no-store\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )?;
    Ok(None)
}
impl Gate {
    /// Accept one pending same-owner connection. Keep the upgraded client in the
    /// page loop; the gate remains available for cancellation between frames.
    pub fn accept_http(&mut self, page: &str) -> io::Result<Option<Client>> {
        let hidden = self.hidden;
        let p = self.proxy(page).map_err(|_| io::ErrorKind::NotFound)?;
        let mut s = p.accept()?;
        let address = s.local_addr()?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut buf = Vec::new();
        while !buf.ends_with(b"\r\n\r\n") {
            if buf.len() >= 16384 {
                return respond(s, "431 Headers Too Large", "");
            }
            let mut byte = [0];
            s.read_exact(&mut byte)?;
            buf.push(byte[0]);
        }
        let mut lines = std::str::from_utf8(&buf).unwrap_or_default().split("\r\n");
        let Some(path) = lines
            .next()
            .and_then(|l| l.strip_prefix("GET ")?.strip_suffix(" HTTP/1.1"))
        else {
            return respond(s, "400 Bad Request", "");
        };
        let mut headers = std::collections::BTreeMap::new();
        for line in lines.take_while(|l| !l.is_empty()) {
            let Some((k, v)) = line.split_once(':') else {
                return respond(s, "400 Bad Request", "");
            };
            if k.is_empty()
                || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                || headers
                    .insert(k.to_ascii_lowercase(), v.trim_matches([' ', '\t']))
                    .is_some()
            {
                return respond(s, "403 Forbidden", "");
            }
        }
        let get = |k: &str| headers.get(k).copied().unwrap_or_default();
        if hidden || headers.contains_key("origin") || !super::valid_host(get("host"), address) {
            return respond(s, "403 Forbidden", "");
        }
        let route = if headers.contains_key("authorization") {
            let supplied = get("authorization")
                .strip_prefix("Bearer ")
                .unwrap_or_default();
            if !bool::from(supplied.as_bytes().ct_eq(p.token.as_bytes())) {
                return respond(s, "401 Unauthorized", "");
            }
            format!("/{}{}", p.token, if path == "/" { "" } else { path })
        } else {
            let supplied = path
                .strip_prefix('/')
                .unwrap_or_default()
                .split('/')
                .next()
                .unwrap_or_default();
            if !bool::from(supplied.as_bytes().ct_eq(p.token.as_bytes())) {
                return respond(s, "401 Unauthorized", "");
            }
            path.to_owned()
        };
        let upgrade = headers.contains_key("upgrade");
        let key = get("sec-websocket-key");
        if upgrade
            && (!get("upgrade").eq_ignore_ascii_case("websocket")
                || !get("connection")
                    .split(',')
                    .any(|v| v.trim().eq_ignore_ascii_case("upgrade"))
                || get("sec-websocket-version") != "13"
                || key.len() != 24
                || STANDARD.decode(key).map_or(true, |v| v.len() != 16))
        {
            return respond(s, "400 Bad Request", "");
        }
        match p.request(&[("host", get("host"))], &route, upgrade, true) {
            Http::Forbidden => respond(s, "403 Forbidden", ""),
            Http::NotFound => respond(s, "404 Not Found", ""),
            Http::Json(v) => respond(s, "200 OK", &v.to_string().replace(&p.token, "[redacted]")),
            Http::Upgrade(generation) => {
                write!(
                    s,
                    "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: {}\r\n\r\n",
                    accept_key(key)
                )?;
                p.active = Some(s.try_clone()?);
                self.pointer = None;
                Ok(Some(Client {
                    socket: s,
                    generation,
                    page: page.into(),
                    address,
                }))
            }
        }
    }
}
impl Client {
    fn send(&mut self, opcode: u8, data: &[u8]) -> io::Result<()> {
        let n = data.len();
        let mut header = vec![0x80 | opcode];
        match n {
            0..=125 => header.push(n as u8),
            126..=65535 => {
                header.push(126);
                header.extend((n as u16).to_be_bytes());
            }
            _ => {
                header.push(127);
                header.extend((n as u64).to_be_bytes());
            }
        }
        self.socket.write_all(&header)?;
        self.socket.write_all(data)
    }
    fn receive(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut message = Vec::new();
        let mut started = false;
        loop {
            let mut h = [0; 2];
            self.socket.read_exact(&mut h)?;
            let opcode = h[0] & 15;
            let fin = h[0] & 128 != 0;
            let short = h[1] & 127;
            if h[0] & 112 != 0
                || h[1] & 128 == 0
                || opcode >= 8 && (!fin || short > 125)
                || !matches!(opcode, 0 | 1 | 8..=10)
                || opcode < 8 && (opcode == 0) != started
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let len = match short {
                126 => {
                    let mut b = [0; 2];
                    self.socket.read_exact(&mut b)?;
                    u16::from_be_bytes(b) as u64
                }
                127 => {
                    let mut b = [0; 8];
                    self.socket.read_exact(&mut b)?;
                    u64::from_be_bytes(b)
                }
                n => n as u64,
            };
            if short == 126 && len < 126
                || short == 127 && len < 65536
                || len > MAX_FRAME as u64
                || opcode < 8 && len as usize > MAX_FRAME - message.len()
            {
                return Err(io::ErrorKind::InvalidData.into());
            }
            let mut mask = [0; 4];
            self.socket.read_exact(&mut mask)?;
            let mut data = vec![0; len as usize];
            self.socket.read_exact(&mut data)?;
            for (i, b) in data.iter_mut().enumerate() {
                *b ^= mask[i % 4];
            }
            match opcode {
                8 => {
                    if len == 1 {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    self.send(8, &[])?;
                    return Ok(None);
                }
                9 => self.send(10, &data)?,
                10 => (),
                _ => {
                    started = true;
                    message.extend(data);
                    if fin {
                        std::str::from_utf8(&message).map_err(|_| io::ErrorKind::InvalidData)?;
                        return Ok(Some(message));
                    }
                }
            }
        }
    }
    /// Forward only admitted requests. The page adapter returns result objects,
    /// never raw protocol envelopes or unfiltered events.
    pub fn step(
        &mut self,
        gate: &mut Gate,
        mut forward: impl FnMut(Value) -> Result<Value, Error>,
    ) -> io::Result<bool> {
        let Some(raw) = self.receive()? else {
            return Ok(false);
        };
        let p = gate
            .proxy(&self.page)
            .map_err(|_| io::ErrorKind::NotConnected)?;
        if p.listener.local_addr()? != self.address || self.generation != p.generation {
            return Err(io::ErrorKind::NotConnected.into());
        }
        let token = p.token.clone();
        let id = serde_json::from_slice::<Value>(&raw)
            .ok()
            .and_then(|v| v["id"].as_i64());
        let result = id
            .ok_or(Error::InvalidCommand)
            .and_then(|_| gate.command(&self.page, self.generation, &raw, None))
            .and_then(|dispatch| match dispatch {
                Dispatch::Reply(v) => Ok(v),
                Dispatch::Forward(cmd) => forward(cmd),
                Dispatch::MaskedTree(cmd) => {
                    let session = cmd["sessionId"].as_str().unwrap_or_default().to_owned();
                    let tree = forward(cmd)?;
                    super::super::snapshot::mask(
                        tree,
                        &session,
                        || Ok(()),
                        |session, id| {
                            let mut probe =
                                json!({"method":"DOM.describeNode","params":{"backendNodeId":id}});
                            if !session.is_empty() {
                                probe["sessionId"] = json!(session);
                            }
                            let v = forward(probe)?;
                            serde_json::from_value(v["node"]["attributes"].clone())
                                .map_err(|_| Error::Retry)
                        },
                    )
                }
            });
        let reply = match result {
            Ok(v) => json!({"id":id,"result":v}),
            Err(e) => json!({"id":id,"error":{"code":-32000,"message":format!("{e:?}")}}),
        };
        let bytes = event(reply).ok_or(io::ErrorKind::InvalidData)?;
        let text = String::from_utf8(bytes).map_err(|_| io::ErrorKind::InvalidData)?;
        self.send(1, text.replace(&token, "[redacted]").as_bytes())?;
        Ok(true)
    }
}
