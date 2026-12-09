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
    pub remote_ssh: bool,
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
            PendingAction::Worktree(_) => lang.tr("Worktree action", "Операция с рабочим деревом"),
            PendingAction::Copy(..) => lang.tr("Copy packages", "Копирование пакетов"),
            PendingAction::Cache(..) => lang.tr("Spot cache operation", "Операция с кэшем Spot"),
            PendingAction::Repo(a) => a.parts().0.label(lang),
            PendingAction::Tg(super::tg::actions::PendingAction::Torrent(_)) => {
                lang.tr("Torrent settings updated", "Настройки торрентов обновлены")
            }
            PendingAction::Tg(_) => lang.tr("Telegram task", "Операция Telegram"),
            PendingAction::ProfileBatch(_) => {
                lang.tr("Save package profile", "Сохранить профиль пакета")
            }
            PendingAction::Deploy(_) => {
                lang.tr("Deploy staged packages", "Публикация выбранных пакетов")
            }
        };
        Self::spawn_contexts(title.into(), lang, move |context| match action {
            PendingAction::Worktree(job) => {
                let mut env = vibe_wt::WtEnv::from_process();
                env.offline |= offline;
                env.directive_cd_file = None;
                let summary = job.execute(&env)?;
                context().emit_json(&serde_json::json!({"summary":summary}))
            }
            PendingAction::Copy(settings, plan) => {
                super::super::tg_spot::copy::run_reviewed(&context(), &settings, &plan, offline)
            }
            PendingAction::Cache(settings, job) => job.execute(&settings, offline, &context()),
            PendingAction::Repo(action) => {
                super::repos::executor::run_task(action, &root, offline, context)
            }
            PendingAction::ProfileBatch(actions) => {
                super::repos::executor::run_profile_batch(actions, &root, offline, context)
            }
            PendingAction::Tg(action) => {
                super::tg::executor::run_task(action, &root, offline, context)
            }
            PendingAction::Deploy(plan) => plan.run_task(&root, offline, context),
        })
    }

    #[cfg(test)]
    fn spawn(
        title: String,
        lang: crate::commands::tg_i18n::UiLang,
        execute: impl FnOnce(&Context) -> anyhow::Result<()> + Send + 'static,
    ) -> Self {
        Self::spawn_contexts(title, lang, move |context| execute(&context()))
    }

    fn spawn_contexts(
        title: String,
        lang: crate::commands::tg_i18n::UiLang,
        execute: impl FnOnce(&mut dyn FnMut() -> Context) -> anyhow::Result<()> + Send + 'static,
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
                // Each CLI step owns fresh invocation state; only output and progress are shared.
                let mut context = || {
                    Context::from_flags(false, true, None, false, AgentModeArg::Auto)
                        .with_json_sink(sink.clone())
                        .with_progress_observer(vibe_core::progress::Progress::new(
                            observer.clone(),
                        ))
                };
                let _options = crate::commands::tg_daemon::options(false, true);
                let _gate = crate::commands::tg_daemon::with_confirm_handler(bridge);
                let _spot = vibe_registry::spot::progress::scope(Arc::new(move |phase| {
                    progress.spot(phase)
                }));
                let error = execute(&mut context)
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
            remote_ssh: crate::commands::tg_daemon::is_remote_ssh(),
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

#[cfg(test)]
#[test]
fn steps_have_independent_pending_plans_and_shared_capture() {
    let mut runner = TaskRunner::spawn_contexts(
        "fresh contexts".into(),
        crate::commands::tg_i18n::UiLang::En,
        |context| {
            let first = context();
            first.defer_json_plan(&serde_json::json!({"first": true}))?;
            let second = context();
            second.flush_json_plans()?;
            second.emit_json(&serde_json::json!({"second": true}))?;
            first.flush_json_plans()
        },
    );
    let result = loop {
        if let Some(result) = runner.poll() {
            break result;
        }
        assert!(runner.started.elapsed() < std::time::Duration::from_secs(5));
        std::thread::sleep(std::time::Duration::from_millis(10));
    };
    assert!(result.error.is_none());
    assert_eq!(result.payloads.len(), 2);
    assert_eq!(result.payloads[0]["second"], true);
    assert_eq!(result.payloads[1]["first"], true);
}

impl Drop for TaskRunner {
    fn drop(&mut self) {
        self.alive.store(false, Ordering::Release);
        self.gate = None;
    }
}
