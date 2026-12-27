#![deny(unsafe_code)]
use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
#[derive(Default, Clone)]
pub struct Sweeper(Arc<Mutex<State>>);
#[derive(Default)]
struct State {
    cursor: usize,
    last: Option<Instant>,
    settled: Option<Instant>,
    retry: Option<Instant>,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Skipped,
    Busy,
    Yield(usize),
    Complete,
    Timeout,
    Failed,
}
#[derive(PartialEq, Eq)]
pub enum Trigger {
    Hourly,
    Now,
    Settled,
}
impl Sweeper {
    pub fn settled(&self) {
        if let Ok(mut state) = self.0.lock() {
            state.settled = Some(Instant::now());
        }
    }
    pub fn delete(&self, f: impl FnOnce()) -> Outcome {
        let Ok(_guard) = self.0.try_lock() else {
            return Outcome::Busy;
        };
        f();
        Outcome::Complete
    }
    pub fn sweep(
        &self,
        trigger: Trigger,
        enabled: bool,
        count: usize,
        mut visit: impl FnMut(usize, &AtomicBool) + Send + 'static,
    ) -> Outcome {
        if !enabled {
            return Outcome::Skipped;
        }
        let state = self.0.clone();
        let abort = Arc::new(AtomicBool::new(false));
        let cancelled = abort.clone();
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut run = || {
                let Ok(mut s) = state.try_lock() else {
                    return Outcome::Busy;
                };
                if trigger == Trigger::Hourly
                    && s.cursor == 0
                    && s.last.is_some_and(|t| t.elapsed().as_secs() < 21600)
                {
                    return Outcome::Skipped;
                }
                if trigger == Trigger::Settled {
                    if s.settled.is_none_or(|t| t.elapsed().as_secs() < 30)
                        || s.retry.is_some_and(|t| t.elapsed().as_secs() < 600)
                    {
                        return Outcome::Skipped;
                    }
                    s.retry = Some(Instant::now());
                    s.settled = None;
                }
                let start = Instant::now();
                while s.cursor < count {
                    if cancelled.load(Ordering::Acquire) || start.elapsed().as_secs() >= 300 {
                        return Outcome::Yield(s.cursor);
                    }
                    visit(s.cursor, &cancelled);
                    if cancelled.load(Ordering::Acquire) {
                        return Outcome::Timeout;
                    }
                    s.cursor += 1;
                }
                s.cursor = 0;
                s.last = Some(Instant::now());
                Outcome::Complete
            };
            let _ = tx.send(run());
        });
        match rx.recv_timeout(Duration::from_secs(900)) {
            Ok(v) => v,
            Err(mpsc::RecvTimeoutError::Disconnected) => Outcome::Failed,
            Err(_) => {
                abort.store(true, Ordering::Release);
                Outcome::Timeout
            }
        }
    }
}
