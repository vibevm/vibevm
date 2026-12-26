#![deny(unsafe_code)]
use super::*;
use crate::launch_seam::{LaunchSpec, Output, ProcessExecutor, PromptChannel, StdioMode};
use std::{
    collections::VecDeque,
    io::Read,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
#[derive(Default, Clone)]
pub struct Gate(Arc<AtomicU8>);
impl Gate {
    pub fn withdraw(&self) -> bool {
        self.0
            .compare_exchange(0, 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    }
    pub fn accept(&self) -> Checked<()> {
        self.0
            .compare_exchange(0, 2, Ordering::SeqCst, Ordering::SeqCst)
            .map(|_| ())
            .map_err(|_| "withdrawn or already dispatched")
    }
    pub fn accepted(&self) -> bool {
        self.0.load(Ordering::SeqCst) == 2
    }
}
#[derive(Default, Debug)]
pub struct Tail {
    pub bytes: Vec<u8>,
    pub truncated: bool,
}
fn drain(stream: Option<Output>) -> std::sync::mpsc::Receiver<Tail> {
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut tail = Tail::default();
        if let Some(mut out) = stream {
            let mut buf = [0; 4096];
            while let Ok(n) = out.read(&mut buf) {
                if n == 0 {
                    break;
                }
                tail.bytes.extend_from_slice(&buf[..n]);
                if tail.bytes.len() > 8192 {
                    tail.truncated = true;
                    tail.bytes.drain(..tail.bytes.len() - 8192);
                }
            }
        }
        let _ = tx.send(tail);
    });
    rx
}
pub fn precheck(
    executor: &dyn ProcessExecutor,
    mut spec: LaunchSpec,
    timeout: Option<u32>,
) -> Checked<(Tail, Tail)> {
    spec.stdio = StdioMode::Pipes;
    spec.prompt = PromptChannel::None;
    let end = Instant::now() + Duration::from_secs(timeout.unwrap_or(60).clamp(1, 600).into());
    let mut child = executor.spawn(spec).map_err(|_| "precheck unavailable")?;
    drop(child.take_stdin());
    let stdout = drain(child.take_stdout());
    let stderr = drain(child.take_stderr());
    loop {
        match child.try_wait() {
            Ok(Some(exit)) => {
                if exit.code != Some(0) {
                    return Err("precheck failed");
                }
                let read = |rx: std::sync::mpsc::Receiver<Tail>| {
                    rx.recv_timeout(end.saturating_duration_since(Instant::now()))
                        .map_err(|_| "precheck output timeout")
                };
                return Ok((read(stdout)?, read(stderr)?));
            }
            Ok(None) if Instant::now() < end => thread::sleep(Duration::from_millis(10)),
            _ => {
                let _ = child.kill();
                return Err("precheck timeout");
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    Manual,
    Scheduled,
    Event,
    Forge,
    Webhook,
    Deadline,
}
impl Cause {
    pub fn label(self, ru: bool) -> &'static str {
        let (en, r) = match self {
            Self::Manual => ("manual", "вручную"),
            Self::Scheduled => ("scheduled", "по расписанию"),
            Self::Event => ("on event", "по событию"),
            Self::Forge => ("on forge event", "по событию форджа"),
            Self::Webhook => ("on webhook", "по вебхуку"),
            Self::Deadline => ("by deadline", "по сроку"),
        };
        if ru { r } else { en }
    }
}
#[derive(Default)]
pub struct Lane {
    pending: VecDeque<(u64, Cause, Gate)>,
    next: u64,
    pub folded: u64,
    payloads: std::collections::BTreeMap<u64, String>,
}
impl Lane {
    pub(super) fn payload(&mut self, id: u64, event: String) {
        self.payloads.insert(id, event);
    }
    pub(super) fn front_payload(&self) -> Option<String> {
        self.payloads.get(&self.pending.front()?.0).cloned()
    }
    pub fn enqueue(&mut self, c: Caller, cause: Cause) -> Checked<(u64, Gate)> {
        if cause == Cause::Manual {
            person(c)?
        }
        if cause == Cause::Scheduled && self.pending.iter().any(|(_, v, _)| *v == cause) {
            self.folded += 1;
            return Err("earlier run already queued");
        }
        if self.pending.len() >= 256 {
            return Err("lane full");
        }
        self.next += 1;
        let gate = Gate::default();
        self.pending.push_back((self.next, cause, gate.clone()));
        Ok((self.next, gate))
    }
    /// The borrow spans precheck through handoff, not agent lifetime. The host launch
    /// seam must claim the gate at prompt acceptance, before any subsequent lookup.
    pub fn dispatch(
        &mut self,
        rule: &Rule,
        trust: &str,
        settled: bool,
        check: impl FnOnce(&str, Option<u32>) -> Checked<()>,
        launch: impl FnOnce(u64, Cause, &Rule, &Gate) -> Checked<()>,
    ) -> Checked<u64> {
        if !settled {
            return Err("waiting for wake");
        }
        if !rule.trusted(trust) {
            return Err("trust this text");
        }
        let (id, cause, gate) = self.pending.pop_front().ok_or("empty lane")?;
        self.payloads.remove(&id);
        let result = (|| {
            if gate.0.load(Ordering::SeqCst) != 0 {
                return Err("withdrawn");
            }
            if cause != Cause::Manual && !rule.meta.enabled {
                return Err("disabled");
            }
            if let Some(cmd) = &rule.meta.precheck {
                check(cmd, rule.meta.timeout)?
            }
            if gate.0.load(Ordering::SeqCst) != 0 {
                return Err("withdrawn");
            }
            launch(id, cause, rule, &gate)
        })();
        gate.withdraw();
        if gate.accepted() {
            Ok(id)
        } else {
            Err(result.err().unwrap_or("not accepted"))
        }
    }
}
