#![deny(unsafe_code)]
//! Line-delimited client bridge. Adapters resolve the pinned host and enforce transport deadlines.
use crate::listener::normalize;
use anyhow::{Result, ensure};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    io::{BufRead, IsTerminal, Read, Write},
    time::{Duration, Instant},
};
const LIMIT: u64 = 64 * 1024 * 1024;
pub enum Reply {
    Frame(Value),
    NoContent,
    Expired,
}
pub trait Upstream {
    fn exchange(&mut self, frame: &Value, deadline: Instant) -> Result<Reply>;
    /// Drop superseded streams and reconnect to the pinned local host only.
    fn reopen(&mut self, deadline: Instant) -> Result<()>;
    fn close(&mut self, deadline: Instant);
}
fn fallback(frame: &Value) -> Value {
    let id = &frame["id"];
    let result = match frame["method"].as_str() {
        Some("initialize") => {
            json!({"protocolVersion":"2025-11-25","capabilities":{"tools":{}},"serverInfo":{"name":"vibe","version":env!("CARGO_PKG_VERSION")}})
        }
        Some("tools/list") => json!({"tools":[]}),
        Some("ping") => json!({}),
        _ => {
            return json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}});
        }
    };
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn exchange(up: &mut dyn Upstream, frame: &Value, init: Option<&Value>) -> Result<Option<Value>> {
    let mut response = up.exchange(frame, Instant::now() + Duration::from_secs(60))?;
    if matches!(response, Reply::Expired) {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut replay = init
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("no handshake"))?;
        up.reopen(deadline)?;
        replay["id"] = if frame["id"] == "bridge-replay" {
            json!(0)
        } else {
            json!("bridge-replay")
        };
        let Reply::Frame(reply) = up.exchange(&replay, deadline)? else {
            anyhow::bail!("handshake refused")
        };
        ensure!(reply["id"] == replay["id"] && reply["result"].is_object());
        ensure!(matches!(
            up.exchange(
                &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
                deadline
            )?,
            Reply::NoContent
        ));
        response = up.exchange(frame, Instant::now() + Duration::from_secs(60))?;
    }
    match response {
        Reply::Frame(v) => {
            ensure!(v["id"] == frame["id"]);
            Ok(Some(v))
        }
        Reply::NoContent if frame.get("id").is_none() => Ok(None),
        _ => anyhow::bail!("invalid upstream reply"),
    }
}
/// None represents a fenced or disabled server. Transport startup failures must not be passed as None.
pub fn connect(
    mut input: impl BufRead,
    mut output: impl Write,
    mut upstream: Option<&mut dyn Upstream>,
    agy: bool,
) -> Result<()> {
    let result = (|| -> Result<()> {
        let mut init = None;
        loop {
            let mut line = Vec::new();
            if input
                .by_ref()
                .take(LIMIT + 1)
                .read_until(b'\n', &mut line)?
                == 0
            {
                break;
            }
            ensure!(line.len() as u64 <= LIMIT);
            let frame: Value = serde_json::from_slice(&line)?;
            ensure!(frame.is_object());
            let mut reply = if let Some(up) = upstream.as_deref_mut() {
                match exchange(up, &frame, init.as_ref()) {
                    Ok(Some(v)) => v,
                    Ok(None) => continue,
                    Err(_) => {
                        up.close(Instant::now() + Duration::from_secs(1));
                        json!({"jsonrpc":"2.0","id":frame["id"],"error":{"code":-32000,"message":"Upstream unavailable"}})
                    }
                }
            } else {
                fallback(&frame)
            };
            if frame.get("id").is_none() {
                continue;
            }
            if frame["method"] == "initialize" && reply.get("result").is_some() {
                init = Some(frame.clone())
            }
            if agy
                && frame["method"] == "tools/list"
                && let Some(tools) = reply.pointer_mut("/result/tools")
            {
                normalize(tools)
            }
            serde_json::to_writer(&mut output, &reply)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
        Ok(())
    })();
    if let Some(up) = upstream {
        up.close(Instant::now() + Duration::from_secs(1));
    }
    result
}
pub type Env = BTreeMap<String, String>;
pub fn sanitized(mut inherited: Env, explicit: Env, structured: bool, windows: bool) -> Env {
    let normalize = |s: &str| {
        if windows {
            s.to_ascii_uppercase()
        } else {
            s.to_string()
        }
    };
    inherited.retain(|k, _| {
        let key = normalize(k);
        !key.starts_with("VIBE_") || structured && key == "VIBE_DATA_PATH"
    });
    for (k, v) in explicit {
        if windows {
            inherited.retain(|key, _| normalize(key) != normalize(&k))
        }
        inherited.insert(k, v);
    }
    inherited
}
pub fn write_env(
    mut output: impl Write + IsTerminal,
    resolve: impl FnOnce() -> Result<Env>,
) -> Result<()> {
    ensure!(
        !output.is_terminal(),
        "invalid argument: stdout is a terminal"
    );
    serde_json::to_writer(&mut output, &resolve()?)?;
    output.flush()?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fenced_tools() {
        let mut out = vec![];
        connect(
            &b"{\"method\":\"tools/list\",\"id\":1}\n"[..],
            &mut out,
            None,
            true,
        )
        .unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(&out).unwrap()["result"]["tools"],
            json!([])
        );
    }
}

pub mod local;
