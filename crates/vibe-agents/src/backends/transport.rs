#![deny(unsafe_code)]
use crate::launch_seam::{Input, LaunchSpec, Output, ProcessExecutor, ProcessHandle};
use serde_json::Value;
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    sync::{Arc, mpsc},
    time::Duration,
};

pub trait Transport {
    fn send(&mut self, frame: &Value) -> io::Result<()>;
    fn receive(&mut self, timeout: Duration) -> io::Result<Value>;
    fn shutdown(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum SignIn {
    Unreadable,
    SignedOut,
    Routed,
}
pub type Handler = Arc<dyn Fn(&str) -> bool + Send + Sync>;
/// Only the interactive handler sees the original link. No diagnostic carries line contents.
pub fn watch(line: &[u8], handler: &Handler) -> Option<SignIn> {
    let Ok(text) = std::str::from_utf8(line) else {
        return Some(SignIn::Unreadable);
    };
    if text.chars().count() > 32768 {
        return Some(SignIn::Unreadable);
    }
    if !login_notice(text) {
        return None;
    }
    let Some(url) = text
        .split([' ', '\t', '\n', '\r', '"', '\'', '<', '>'])
        .find(|v| v.starts_with("https://") && v.len() > 8 && !v[8..].starts_with('/'))
    else {
        return Some(SignIn::Unreadable);
    };
    Some(if handler(url) {
        SignIn::Routed
    } else {
        SignIn::SignedOut
    })
}

fn login_notice(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    [
        "sign in",
        "sign-in",
        "signin",
        "sign_in",
        "login",
        "oauth",
        "authorize",
        "auth_url",
        "authurl",
        "token=",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
}

pub struct Stdio {
    child: Box<dyn ProcessHandle>,
    writer: Option<Input>,
    frames: mpsc::Receiver<io::Result<Value>>,
    limit: usize,
}
fn pump(
    stream: Output,
    stdout: bool,
    limit: usize,
    tx: mpsc::SyncSender<io::Result<Value>>,
    handler: Handler,
    notice: Arc<dyn Fn(SignIn) + Send + Sync>,
) {
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = Vec::new();
        match reader
            .by_ref()
            .take(limit as u64 + 1)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => break,
            _ => {}
        }
        if line.len() > limit || line.pop() != Some(b'\n') {
            notice(SignIn::Unreadable);
            if stdout {
                let _ = tx.send(Err(io::ErrorKind::InvalidData.into()));
            }
            break;
        }
        if stdout
            && let Ok(v) = serde_json::from_slice::<Value>(&line)
            && v["jsonrpc"] == "2.0"
        {
            if matches!(
                v["method"].as_str(),
                Some("auth/login" | "session/sign_in" | "sign_in")
            ) {
                notice(watch(&line, &handler).unwrap_or(SignIn::Unreadable));
                continue;
            }
            let mut v = v;
            if let Some(text) = v.pointer_mut("/params/update/content/text")
                && let Some(message) = text.as_str()
                && login_notice(message)
                && message.contains("://")
            {
                notice(watch(message.as_bytes(), &handler).unwrap_or(SignIn::Unreadable));
                *text = Value::String("[sign-in link removed]".into());
            }
            if tx.send(Ok(v)).is_err() {
                break;
            }
            continue;
        }
        if let Some(state) = watch(&line, &handler) {
            notice(state)
        } else if stdout {
            notice(SignIn::Unreadable)
        }
    }
}
impl Stdio {
    pub fn spawn(
        executor: &dyn ProcessExecutor,
        spec: LaunchSpec,
        limit: usize,
        handler: Handler,
        notice: Arc<dyn Fn(SignIn) + Send + Sync>,
    ) -> io::Result<Self> {
        if !(1024..=64 * 1024 * 1024).contains(&limit) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut child = executor.spawn(spec).map_err(|_| io::ErrorKind::Other)?;
        let (Some(writer), Some(stdout), Some(stderr)) =
            (child.take_stdin(), child.take_stdout(), child.take_stderr())
        else {
            let _ = child.kill();
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        let (tx, frames) = mpsc::sync_channel(64);
        let (h, n) = (handler.clone(), notice.clone());
        std::thread::spawn(move || pump(stderr, false, 131074, mpsc::sync_channel(1).0, h, n));
        std::thread::spawn(move || pump(stdout, true, limit, tx, handler, notice));
        Ok(Self {
            child,
            writer: Some(writer),
            frames,
            limit,
        })
    }
    pub fn close_input(&mut self) {
        self.writer.take();
    }
}
impl Transport for Stdio {
    fn send(&mut self, frame: &Value) -> io::Result<()> {
        let mut line = serde_json::to_vec(frame)?;
        line.push(b'\n');
        if line.len() > self.limit {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let writer = self.writer.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        writer.write_all(&line)?;
        writer.flush()
    }
    fn receive(&mut self, timeout: Duration) -> io::Result<Value> {
        self.frames.recv_timeout(timeout).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => io::ErrorKind::TimedOut,
            mpsc::RecvTimeoutError::Disconnected => io::ErrorKind::UnexpectedEof,
        })?
    }
    fn shutdown(&mut self) -> io::Result<()> {
        self.close_input();
        if self.child.alive()? {
            self.child.kill()?;
        }
        self.child.wait()?;
        Ok(())
    }
}
impl Drop for Stdio {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}
