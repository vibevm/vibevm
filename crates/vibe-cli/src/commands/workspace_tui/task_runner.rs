//! Invocation-owned background execution. Action consent never substitutes for Write-Gate consent.
mod gate;
pub(super) mod progress;
#[cfg(test)]
mod tests;

use super::PendingAction;
use crate::{cli::AgentModeArg, output::Context};
use gate::GateBridge;
pub(super) use gate::GatePrompt;
pub(super) use progress::TaskProgress;
use ratatui_crossterm::crossterm::event::{KeyEvent, KeyEventKind};
use serde_json::Value;
use std::{
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    time::Instant,
};

pub(super) struct TaskResult {
    pub payloads: Vec<Value>,
    pub error: Option<String>,
}

pub(super) struct TaskRunner {
    pub title: String,
    pub progress: TaskProgress,
    pub gate: Option<GatePrompt>,
    pub started: Instant,
    updates: Arc<Mutex<TaskProgress>>,
    prompts: Receiver<GatePrompt>,
    results: Receiver<TaskResult>,
    alive: Arc<AtomicBool>,
    finished: bool,
}

impl TaskRunner {
    pub fn start(
        action: PendingAction,
        root: PathBuf,
        offline: bool,
        lang: crate::commands::tg_i18n::UiLang,
    ) -> Self {
        let title = match &action {
            PendingAction::Repo(a) => a.parts().0.label(lang),
            PendingAction::Tg(_) => lang.tr("Telegram task", "Операция Telegram"),
        };
        Self::spawn(title.into(), lang, move |ctx| match action {
            PendingAction::Repo(action) => {
                super::repos::executor::run_task(action, &root, offline, || ctx.clone())
            }
            PendingAction::Tg(action) => {
                super::tg::executor::run_task(action, &root, offline, || ctx.clone())
            }
        })
    }

    fn spawn(
        title: String,
        lang: crate::commands::tg_i18n::UiLang,
        execute: impl FnOnce(&Context) -> anyhow::Result<()> + Send + 'static,
    ) -> Self {
        let (prompt_tx, prompts) = mpsc::sync_channel(1);
        let (result_tx, results) = mpsc::sync_channel(1);
        let updates = Arc::new(Mutex::new(TaskProgress::default()));
        let alive = Arc::new(AtomicBool::new(true));
        let bridge = Arc::new(GateBridge::new(prompt_tx, alive.clone()));
        let observer = Arc::new(progress::Observer(updates.clone(), lang));
        let progress = observer.clone();
        let spawn_error = result_tx.clone();
        let spawned = std::thread::Builder::new()
            .name("workspace-task".into())
            .spawn(move || {
                let sink = Arc::new(Mutex::new(Vec::new()));
                let ctx = Context::from_flags(false, true, None, false, AgentModeArg::Auto)
                    .with_json_sink(sink.clone())
                    .with_progress_observer(vibe_core::progress::Progress::new(observer));
                let _options = crate::commands::tg_daemon::options(false, true);
                let _gate = crate::commands::tg_daemon::with_confirm_handler(bridge);
                let _spot = vibe_registry::spot::progress::scope(Arc::new(move |phase| {
                    progress.spot(phase)
                }));
                let error = execute(&ctx)
                    .err()
                    .map(|error| progress::clean(&error.to_string()));
                let payloads = match sink.lock() {
                    Ok(mut values) => std::mem::take(&mut *values),
                    Err(_) => {
                        let _ = result_tx.send(TaskResult {
                            payloads: Vec::new(),
                            error: Some("Result capture unavailable".into()),
                        });
                        return;
                    }
                };
                let _ = result_tx.send(TaskResult { payloads, error });
            });
        if spawned.is_err() {
            let _ = spawn_error.send(TaskResult {
                payloads: Vec::new(),
                error: Some("Unable to start background task".into()),
            });
        }
        Self {
            title,
            progress: TaskProgress::default(),
            gate: None,
            started: Instant::now(),
            updates,
            prompts,
            results,
            alive,
            finished: false,
        }
    }

    /// Drain at most one prompt and read a single coalesced progress snapshot per tick.
    pub fn poll(&mut self) -> Option<TaskResult> {
        if self.finished {
            return None;
        }
        if let Ok(progress) = self.updates.lock() {
            self.progress = progress.clone();
        }
        if self.gate.is_none() {
            self.gate = self.prompts.try_recv().ok();
        }
        let result = match self.results.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => TaskResult {
                payloads: Vec::new(),
                error: Some("Background task disconnected".into()),
            },
        };
        // A terminal result can race the first snapshot; include the worker's final update.
        if let Ok(progress) = self.updates.lock() {
            self.progress = progress.clone();
        }
        self.finished = true;
        self.alive.store(false, Ordering::Release);
        self.gate = None;
        Some(result)
    }

    /// Running tasks own the input surface; only an explicit gate can approve writes.
    pub fn key(&mut self, key: KeyEvent) -> bool {
        if key.kind != KeyEventKind::Press {
            return true;
        }
        if self.gate.as_mut().is_some_and(|gate| gate.key(key)) {
            self.gate = None;
        }
        true
    }
}

impl Drop for TaskRunner {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        self.gate = None;
    }
}
