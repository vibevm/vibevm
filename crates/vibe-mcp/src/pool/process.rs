#![deny(unsafe_code)]
use super::*;
use anyhow::{Result, ensure};
use std::{
    io::{BufRead, BufReader, Read, Write},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
};

struct Process {
    child: std::process::Child,
    tx: mpsc::SyncSender<Vec<u8>>,
    rx: mpsc::Receiver<Value>,
}
impl Process {
    fn start(
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Result<Box<dyn Child>> {
        let mut cmd = Command::new(program);
        cmd.args(args)
            .env_clear()
            .envs(env)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn()?;
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap());
        let (tx, requests) = mpsc::sync_channel::<Vec<u8>>(1);
        let (responses, rx) = mpsc::sync_channel(1);
        let process = Box::new(Self { child, tx, rx });
        thread::Builder::new().spawn(move || {
            for bytes in requests {
                if input.write_all(&bytes).is_err() {
                    break;
                }
            }
        })?;
        thread::Builder::new().spawn(move || {
            loop {
                let mut line = Vec::new();
                if output
                    .by_ref()
                    .take(64 * 1024 * 1024)
                    .read_until(b'\n', &mut line)
                    .is_err()
                    || !line.ends_with(b"\n")
                {
                    break;
                }
                let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                    break;
                };
                if v.get("id").is_some() && responses.send(v).is_err() {
                    break;
                }
            }
        })?;
        Ok(process)
    }
}
impl Child for Process {
    fn exchange(&mut self, frame: &Value, abort: &Abort) -> Result<Value> {
        let start = Instant::now();
        let mut bytes = serde_json::to_vec(frame)?;
        bytes.push(b'\n');
        loop {
            ensure!(!abort.revoked() && start.elapsed() < Duration::from_secs(60));
            match self.tx.try_send(bytes) {
                Ok(()) => break,
                Err(mpsc::TrySendError::Full(b)) => {
                    bytes = b;
                    thread::sleep(Duration::from_millis(5))
                }
                Err(_) => anyhow::bail!("stdin closed"),
            }
        }
        if frame.get("id").is_none() {
            return Ok(Value::Null);
        }
        loop {
            ensure!(!abort.revoked() && start.elapsed() < Duration::from_secs(60));
            match self.rx.recv_timeout(Duration::from_millis(20)) {
                Ok(v) => {
                    ensure!(v["id"] == frame["id"] && v.get("method").is_none());
                    return Ok(v);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!("stdout closed"),
                Err(_) => {}
            }
        }
    }
    fn stop(&mut self, _budget: Duration) {
        if matches!(self.child.try_wait(), Ok(None)) {
            #[cfg(unix)]
            let _ = Command::new("/bin/kill")
                .env_clear()
                .args(["-KILL", "--", &format!("-{}", self.child.id())])
                .stderr(Stdio::null())
                .status();
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}
impl Drop for Process {
    fn drop(&mut self) {
        self.stop(Duration::from_secs(5))
    }
}
impl Pool {
    /// Call under the per-server mutex. Never inherit the host's private environment.
    pub fn dispatch(
        &mut self,
        r: Request,
        program: &str,
        args: &[String],
        env: &BTreeMap<String, String>,
    ) -> Response {
        if r.abort.revoked() {
            return error(401, "revoked");
        }
        self.configure(Some(fingerprint(program, args, env)));
        self.request(r, || Process::start(program, args, env))
    }
}
#[cfg(all(test, unix))]
#[test]
fn replaces_live_child() {
    let mut p = Pool::default();
    let env = BTreeMap::new();
    let init = || Request {
        path: "/".into(),
        session: None,
        body: json!({"method":"initialize","id":1}),
        delete: false,
        abort: Abort::default(),
    };
    let args = [
        "-c".into(),
        "while read line; do printf '%s\\n' '{\"id\":1,\"result\":{}}'; done".into(),
    ];
    let first = p.dispatch(init(), "/bin/sh", &args, &env);
    assert_eq!(first.status, 200);
    let mut r = init();
    r.session = first.session;
    r.delete = true;
    assert_eq!(p.dispatch(r, "/bin/false", &[], &env).status, 404);
    assert_eq!(p.dispatch(init(), "/absent", &[], &env).status, 503);
    assert!(p.failed.is_some());
}
