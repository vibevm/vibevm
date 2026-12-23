#![deny(unsafe_code)]
specmark::scope!("spec://org.vibevm.core/vibevm/modules/vibe-agents/PROP-A04-hooks#transport");
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    io::Read,
    net::TcpStream,
    time::{Duration, Instant},
};
pub(super) fn json(bytes: &[u8]) -> Option<Value> {
    if bytes.len() > LIMIT {
        return None;
    }
    let s = std::str::from_utf8(bytes)
        .ok()?
        .trim_start_matches('\u{feff}')
        .trim();
    if s.is_empty() {
        return Some(json!({}));
    }
    let (mut quoted, mut escape, mut depth, mut count) = (false, false, 0usize, 0);
    for c in s.bytes() {
        if escape {
            escape = false;
            continue;
        }
        if quoted && c == b'\\' {
            escape = true;
            continue;
        }
        if c == b'"' {
            quoted = !quoted;
            continue;
        }
        if quoted {
            continue;
        }
        match c {
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth = depth.checked_sub(1)?,
            b',' | b':' => (),
            _ => continue,
        }
        count += 1;
        if count > 131072 || depth > 64 {
            return None;
        }
    }
    serde_json::from_str(s).ok()
}
fn decode(s: &str) -> Option<String> {
    let mut out = vec![];
    let mut it = s.bytes();
    while let Some(b) = it.next() {
        out.push(match b {
            b'+' => b' ',
            b'%' => {
                u8::from_str_radix(std::str::from_utf8(&[it.next()?, it.next()?]).ok()?, 16).ok()?
            }
            _ => b,
        })
    }
    String::from_utf8(out).ok()
}
fn form(bytes: &[u8]) -> Option<Value> {
    let mut obj = json!({});
    for pair in std::str::from_utf8(bytes).ok()?.split('&') {
        let (k, v) = pair.split_once('=')?;
        obj[decode(k)?] = Value::String(decode(v)?)
    }
    Some(obj)
}
type Headers = HashMap<String, String>;
fn envelope(
    body: &[u8],
    h: &Headers,
    source: Option<Tier1Agent>,
    notify: bool,
) -> Option<Envelope> {
    let mut obj = if h
        .get("content-type")
        .is_some_and(|s| s.starts_with("application/x-www-form-urlencoded"))
    {
        form(body)?
    } else {
        json(body)?
    };
    if let Some(provider) = source {
        let packed = h
            .get("x-vibe-metadata")
            .map(|s| STANDARD.decode(s))
            .transpose()
            .ok()?
            .map(String::from_utf8)
            .transpose()
            .ok()?;
        let fields: Vec<_> = packed
            .as_deref()
            .unwrap_or_default()
            .split('\x1f')
            .collect();
        if packed.is_some() && fields.len() != 6 {
            return None;
        }
        let field = |i: usize, key: &str, header: &str| {
            if packed.is_some() {
                fields[i].to_owned()
            } else {
                h.get(header)
                    .cloned()
                    .or_else(|| obj[key].as_str().map(str::to_owned))
                    .unwrap_or_default()
            }
        };
        let pane_key = field(0, "paneKey", "x-vibe-pane-key");
        let tab_id = field(1, "tabId", "x-vibe-tab-id");
        let launch_token = field(2, "launchToken", "x-vibe-launch-token");
        let agent_process = match obj.get("agentProcess") {
            Some(Value::String(s)) => Some(serde_json::from_value(json(s.as_bytes())?).ok()?),
            Some(v) => serde_json::from_value(v.clone()).ok()?,
            None => None,
        };
        let mut payload = match obj.get("payload") {
            Some(Value::String(s)) => json(s.as_bytes())?,
            Some(v) => v.clone(),
            None => obj.clone(),
        };
        if !payload.is_object() {
            return None;
        }
        if let Some(name) = obj.get("hook_event_name") {
            payload["hook_event_name"] = name.clone()
        }
        return Some(Envelope {
            pane_key,
            tab_id,
            launch_token,
            provider,
            agent_process,
            payload,
            notify,
            is_replay: false,
        });
    }
    if !obj.is_object() {
        return None;
    }
    obj["notify"] = json!(notify);
    serde_json::from_value(obj).ok()
}
fn route(path: &str) -> Option<String> {
    let mut parts = vec![];
    if !path.starts_with('/') {
        return None;
    }
    for part in path.split('?').next()?.split('/').skip(1) {
        match part.to_ascii_lowercase().replace("%2e", ".").as_str() {
            "." => (),
            ".." => {
                parts.pop();
            }
            _ => parts.push(part),
        }
    }
    Some(parts.join("/"))
}
fn read(socket: &mut TcpStream, mut buf: &mut [u8], start: Instant) -> io::Result<()> {
    while !buf.is_empty() {
        socket.set_read_timeout(Some(
            Duration::from_secs(2)
                .checked_sub(start.elapsed())
                .ok_or(io::ErrorKind::TimedOut)?,
        ))?;
        let n = socket.read(buf)?;
        if n == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "truncated request",
            ));
        }
        buf = &mut buf[n..];
    }
    Ok(())
}
pub(super) fn request(
    socket: &mut TcpStream,
    secret: &str,
    enabled: bool,
    mut receive: impl FnMut(Envelope),
) -> io::Result<u16> {
    let start = Instant::now();
    let mut bytes = Vec::new();
    while !bytes.ends_with(b"\r\n\r\n") {
        if bytes.len() >= 16384 {
            return Err(invalid());
        }
        let mut b = [0];
        read(socket, &mut b, start)?;
        bytes.push(b[0]);
    }
    let mut lines = std::str::from_utf8(&bytes)
        .map_err(|_| invalid())?
        .split("\r\n");
    let mut first = lines.next().unwrap_or_default().split_whitespace();
    if first.next() != Some("POST") {
        return Ok(404);
    }
    let path = first.next().unwrap_or_default();
    let mut h = Headers::new();
    for line in lines.take_while(|l| !l.is_empty()) {
        let (k, v) = line.split_once(':').ok_or_else(invalid)?;
        if h.insert(k.to_ascii_lowercase(), v.trim().to_owned())
            .is_some()
        {
            return Ok(403);
        }
    }
    if !matches_secret(
        secret,
        h.get("x-vibe-agents-token").map_or("", String::as_str),
    ) {
        return Ok(403);
    }
    let route = route(path).unwrap_or_default();
    let source = match route.as_str() {
        "v1/health" => return Ok(204),
        _ if !enabled => return Ok(404),
        "v1/hook" | "v1/notify" => None,
        s => match s.strip_prefix("hook/").and_then(Tier1Agent::from_app) {
            Some(p) => Some(p),
            None => return Ok(404),
        },
    };
    if h.contains_key("transfer-encoding") {
        return Ok(204);
    }
    let len = h
        .get("content-length")
        .map_or(Ok(0), |s| s.parse::<usize>())
        .map_err(|_| invalid())?;
    if len > LIMIT {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "payload too large",
        ));
    }
    let mut buf = vec![0; len];
    read(socket, &mut buf, start)?;
    if let Some(e) = envelope(&buf, &h, source, route == "v1/notify").filter(Envelope::valid) {
        receive(e)
    }
    Ok(204)
}
