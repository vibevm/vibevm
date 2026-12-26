#![deny(unsafe_code)]
use super::*;
use std::{
    net::{Ipv4Addr, TcpStream},
    path::{Path, PathBuf},
};
use vibe_safefs::Project;

/// The address is never taken from an environment variable or an upstream response.
pub struct Local {
    root: PathBuf,
    port: u16,
    token: String,
    path: String,
    session: Option<String>,
}
impl Local {
    pub fn open(root: &Path, path: &str) -> Result<Self> {
        ensure!(path.starts_with('/') && path.bytes().all(|b| b.is_ascii_graphic()));
        let parent = Project::open(root)?.root_dir()?;
        parent.verify_user_owned_parent()?;
        let (dir, _, _) = parent
            .private_child_rehardening("mcp", false)?
            .ok_or_else(|| anyhow::anyhow!("listener unavailable"))?;
        let data = dir
            .read_private_metadata("listener.json", 4096)?
            .ok_or_else(|| anyhow::anyhow!("listener unavailable"))?;
        #[derive(serde::Deserialize)]
        struct Endpoint {
            port: u16,
            token: String,
        }
        let Endpoint { port, token } = serde_json::from_slice(&data)?;
        ensure!(port != 0 && token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit()));
        Ok(Self {
            root: root.into(),
            port,
            token,
            path: path.into(),
            session: None,
        })
    }
    pub fn live_port(root: &Path) -> Option<u16> {
        let mut client = Self::open(root, "/health").ok()?;
        let (status, body) = client
            .request(
                false,
                &json!({"jsonrpc":"2.0","id":0,"method":"ping"}),
                Instant::now() + Duration::from_millis(150),
            )
            .ok()?;
        (status == 200 && body["ok"] == true).then_some(client.port)
    }
    fn request(&mut self, delete: bool, frame: &Value, deadline: Instant) -> Result<(u16, Value)> {
        let remaining = || {
            deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| anyhow::anyhow!("listener timeout"))
        };
        let mut socket =
            TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, self.port).into(), remaining()?)?;
        socket.set_write_timeout(Some(remaining()?))?;
        let bytes = serde_json::to_vec(frame)?;
        let method = if delete { "DELETE" } else { "POST" };
        let session = self
            .session
            .as_ref()
            .map(|s| format!("Mcp-Session-Id: {s}\r\n"))
            .unwrap_or_default();
        write!(
            socket,
            "{method} {} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nAuthorization: Bearer {}\r\n{session}Content-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            self.path,
            self.port,
            self.token,
            bytes.len()
        )?;
        socket.write_all(&bytes)?;
        let mut raw = Vec::new();
        let mut buf = [0; 8192];
        loop {
            socket.set_read_timeout(Some(remaining()?))?;
            let n = socket.read(&mut buf)?;
            if n == 0 {
                break;
            }
            ensure!(raw.len() + n <= LIMIT as usize);
            raw.extend_from_slice(&buf[..n]);
        }
        let end = raw
            .windows(4)
            .position(|w| w == b"\r\n\r\n")
            .filter(|n| *n <= 16384)
            .ok_or_else(|| anyhow::anyhow!("listener protocol"))?;
        let mut lines = std::str::from_utf8(&raw[..end])?.lines();
        let status = lines
            .next()
            .and_then(|l| l.split_whitespace().nth(1))
            .ok_or_else(|| anyhow::anyhow!("missing status"))?
            .parse()?;
        for line in lines {
            if let Some(id) = line.strip_prefix("Mcp-Session-Id: ") {
                ensure!(!id.is_empty() && id.bytes().all(|b| b.is_ascii_graphic()));
                self.session = Some(id.into());
            }
        }
        Ok((
            status,
            serde_json::from_slice(&raw[end + 4..])
                .map_err(|_| anyhow::anyhow!("invalid listener response"))?,
        ))
    }
}
impl Upstream for Local {
    fn exchange(&mut self, frame: &Value, deadline: Instant) -> Result<Reply> {
        match self.request(false, frame, deadline)? {
            (404, _) if self.session.is_some() => Ok(Reply::Expired),
            (200..=204, _) if frame.get("id").is_none() => Ok(Reply::NoContent),
            (200, v) => Ok(Reply::Frame(v)),
            _ => anyhow::bail!("listener refused request"),
        }
    }
    fn reopen(&mut self, _: Instant) -> Result<()> {
        *self = Self::open(&self.root, &self.path)?;
        Ok(())
    }
    fn close(&mut self, deadline: Instant) {
        if self.session.is_some() {
            let _ = self.request(true, &Value::Null, deadline);
            self.session = None;
        }
    }
}
