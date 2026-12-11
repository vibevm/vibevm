//! One process per request. Never return child diagnostics or untrusted error text.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL"
);
use super::{ProviderError, ProviderProgressEvent};
use crate::ResolvedLauncher;
use serde_json::Value;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, SyncSender},
    thread,
    time::{Duration, Instant},
};

pub(super) const PROTOCOL: &str = "vibe-pkg-provider/1";
const OUT: usize = 2 * 1024 * 1024;
const ERR: usize = 128 * 1024;
pub(super) const MALFORMED: &str = "malformed provider response";
#[derive(Debug)]
pub(super) struct CliTransport {
    pub launcher: ResolvedLauncher,
    pub runtime: PathBuf,
}
struct Reap(Child);
impl Drop for Reap {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
enum Event {
    Data(Vec<u8>),
    Eof,
    Wrote,
    Failure(&'static str),
}
fn drain(mut pipe: impl Read + Send + 'static, stdout: bool, tx: SyncSender<Event>) {
    thread::spawn(move || {
        let mut seen = 0;
        let mut buf = [0; 8192];
        loop {
            let n = match pipe.read(&mut buf) {
                Ok(0) => {
                    let _ = tx.send(Event::Eof);
                    return;
                }
                Ok(n) => n,
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    let _ = tx.send(Event::Failure("pipe read failed"));
                    return;
                }
            };
            seen += n;
            if seen > if stdout { OUT } else { ERR } {
                let _ = tx.send(Event::Failure("provider output exceeded limit"));
                return;
            }
            if stdout && tx.send(Event::Data(buf[..n].to_vec())).is_err() {
                return;
            }
        }
    });
}

impl CliTransport {
    #[specmark::spec(
        deviates = "spec://org.vibevm.core/vibevm/common/PROP-097#EXTERNAL-PACKAGE-PROVIDER-PROTOCOL",
        reason = "The CLI subprocess environment is composed here from the protocol bootstrap allowlist only."
    )]
    pub fn call(
        &self,
        id: &str,
        mut req: Value,
        offline: bool,
        progress: Option<&dyn Fn(ProviderProgressEvent)>,
    ) -> Result<Value, ProviderError> {
        if offline {
            return Err(ProviderError::Offline {
                provider_id: id.into(),
            });
        }
        let fail = |msg: &str| ProviderError::op(id, msg);
        req["protocol"] = PROTOCOL.into();
        let install = req["op"] == "install";
        let slow = install || req["op"] == "uninstall";
        let mut input = serde_json::to_vec(&req).map_err(|_| fail("invalid provider request"))?;
        input.push(b'\n');
        fs::create_dir_all(&self.runtime).map_err(|e| ProviderError::op(id, e))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&self.runtime, fs::Permissions::from_mode(0o700))
                .map_err(|e| ProviderError::op(id, e))?;
        }
        let l = &self.launcher;
        let mut cmd = Command::new(&l.executable);
        cmd.env_clear()
            .args(&l.args)
            .arg("--vibe-provider-rpc")
            .current_dir(l.working_directory.as_ref().unwrap_or(&self.runtime));
        for key in ["PATH", "PATHEXT", "SystemRoot", "SYSTEMDRIVE", "WINDIR"] {
            if let Some(value) = std::env::var_os(key) {
                cmd.env(key, value);
            }
        }
        // Only locale overrides are transferable across this boundary; never propagate arbitrary manifest env.
        for (key, value) in &l.env {
            if matches!(key.as_str(), "LC_CTYPE" | "LC_MESSAGES" | "LANGUAGE") {
                cmd.env(key, value);
            }
        }
        for key in ["HOME", "USERPROFILE", "TMPDIR", "TEMP", "TMP"] {
            cmd.env(key, &self.runtime);
        }
        cmd.env("LANG", "C.UTF-8")
            .env("PYTHONIOENCODING", "utf-8")
            .env("PYTHONUTF8", "1");
        let deadline = Instant::now() + Duration::from_secs(if slow { 300 } else { 15 });
        let mut child = Reap(
            cmd.stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|_| fail("cannot start provider launcher"))?,
        );
        let (tx, rx) = mpsc::sync_channel(8);
        drain(
            child
                .0
                .stdout
                .take()
                .ok_or_else(|| fail("missing provider pipe"))?,
            true,
            tx.clone(),
        );
        drain(
            child
                .0
                .stderr
                .take()
                .ok_or_else(|| fail("missing provider pipe"))?,
            false,
            tx.clone(),
        );
        let mut stdin = child
            .0
            .stdin
            .take()
            .ok_or_else(|| fail("missing provider pipe"))?;
        thread::spawn(move || {
            let r = stdin.write_all(&input);
            drop(stdin);
            let _ = tx.send(if r.is_ok() {
                Event::Wrote
            } else {
                Event::Failure("request write failed")
            });
        });
        let mut done = 0;
        let mut line = Vec::new();
        let mut result = None;
        let mut parse = |line: &[u8]| -> Result<(), ProviderError> {
            let value: Value = serde_json::from_slice(line).map_err(|_| fail(MALFORMED))?;
            if result.is_some() {
                return Err(fail("unexpected extra response"));
            }
            if install && value["event"] == "progress" {
                let mut event: ProviderProgressEvent =
                    serde_json::from_value(value).map_err(|_| fail(MALFORMED))?;
                event.message = event
                    .message
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(512)
                    .collect();
                if let Some(cb) = progress {
                    cb(event);
                }
            } else {
                result = Some(value);
            }
            Ok(())
        };
        while done < 3 {
            let remain = deadline
                .checked_duration_since(Instant::now())
                .ok_or_else(|| fail("provider timed out"))?;
            match rx
                .recv_timeout(remain)
                .map_err(|_| fail("provider timed out or pipe closed"))?
            {
                Event::Data(chunk) => {
                    for bytes in chunk.split_inclusive(|b| *b == b'\n') {
                        line.extend_from_slice(bytes);
                        if line.last() == Some(&b'\n') {
                            parse(&line)?;
                            line.clear();
                        }
                    }
                }
                Event::Eof | Event::Wrote => done += 1,
                Event::Failure(msg) => return Err(fail(msg)),
            }
        }
        if !line.is_empty() {
            parse(&line)?;
        }
        loop {
            if Instant::now() >= deadline {
                return Err(fail("provider timed out"));
            }
            if let Some(status) = child
                .0
                .try_wait()
                .map_err(|_| fail("provider wait failed"))?
            {
                if !status.success() {
                    return Err(fail("provider exited unsuccessfully"));
                }
                break;
            }
            thread::sleep(Duration::from_millis(5));
        }
        let v = result.ok_or_else(|| fail(MALFORMED))?;
        if v["protocol"] != PROTOCOL {
            return Err(fail(MALFORMED));
        }
        match v["ok"].as_bool() {
            Some(true) => Ok(v),
            Some(false) if v["code"] == "not_found" => Err(ProviderError::NotFound {
                provider_id: id.into(),
                query: req
                    .get("query")
                    .or_else(|| req.get("name"))
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(128)
                    .collect(),
            }),
            Some(false) => Err(fail("provider reported an operational error")),
            None => Err(fail(MALFORMED)),
        }
    }
}
