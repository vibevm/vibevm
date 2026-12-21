#![deny(unsafe_code)]
//! Workspace lifecycle for foreground login and in-place background jobs.
use super::{
    result_view::{ResultEvent, ResultKind, ResultView},
    task_runner::{TaskResult, TaskRunner},
    *,
};
use crate::commands::tree::tui::ui::{Toast, ToastKind};
use repos::actions::PendingAction as Repo;
use tg::actions::PendingAction as Tg;

#[derive(Default)]
pub(super) struct Jobs {
    running: Option<(TaskRunner, Completion)>,
    result: Option<ResultView>,
    gc_preview: Option<repos::actions::ActionValues>,
    toast: Option<Toast>,
    worktree_refresh_due: bool,
    batch_warning: Option<&'static str>,
}
// Keep only completion metadata in the UI. PIN-bearing actions move into the
// worker without cloning secret input or retaining it until the next redraw.
enum Completion {
    Worktree(Box<worktrees::WorktreeJobRequest>),
    Copy(Box<super::repos::cherry_pick::CopyPlan>),
    Cache(ResultKind),
    Repo(Repo),
    ProfileBatch,
    Deploy,
    Network {
        alias: Option<String>,
        status: bool,
        health: bool,
    },
}
impl Completion {
    fn for_action(action: &PendingAction) -> Self {
        match action {
            PendingAction::Worktree(job) => Self::Worktree(job.clone()),
            PendingAction::Copy(_, plan) => Self::Copy(plan.clone()),
            PendingAction::Cache(_, job) => Self::Cache(job.result_kind()),
            PendingAction::Repo(a) => Self::Repo(a.clone()),
            PendingAction::ProfileBatch(_) => Self::ProfileBatch,
            PendingAction::Deploy(_) => Self::Deploy,
            PendingAction::Tg(a) => {
                let alias = match a {
                    Tg::Status { account }
                    | Tg::Default { account }
                    | Tg::Rename { account, .. }
                    | Tg::Remove { account, .. }
                    | Tg::Revoke { account, .. } => Some(account.clone()),
                    _ => None,
                };
                Self::Network {
                    alias,
                    status: matches!(a, Tg::Status { .. }),
                    health: matches!(a, Tg::CheckAll { .. }),
                }
            }
        }
    }
}
impl Completion {
    fn result_kind(&self) -> Option<ResultKind> {
        Some(match self {
            Self::Copy(_) => ResultKind::Copy,
            Self::Cache(kind) => *kind,
            Self::Repo(Repo::InfoAndLink(_)) => ResultKind::InfoAndLink,
            Self::Repo(Repo::Gc(_)) => ResultKind::Gc,
            Self::Repo(Repo::Publish(_)) => ResultKind::Publish,
            Self::Repo(Repo::Share(_)) => ResultKind::Share,
            Self::Repo(Repo::Export(_)) => ResultKind::ExportAccess,
            Self::Repo(Repo::CreateSpot(_)) => ResultKind::CreateSpot,
            Self::Repo(Repo::Install(_)) => ResultKind::Install,
            Self::Network { status: true, .. } => ResultKind::TgStatus,
            _ => return None,
        })
    }
}
impl WorkspaceApp {
    pub(super) fn worktree_job_running(&self) -> bool {
        matches!(self.jobs.running, Some((_, Completion::Worktree(_))))
    }
    pub(super) fn submit(&mut self, action: PendingAction) -> Control<AppEvent> {
        if self.is_selector() {
            return self.inspection_only();
        }
        if self.jobs.running.is_some() {
            return Control::Unchanged;
        }
        if let PendingAction::Worktree(job) = &action
            && let Err(e) = self.guard_worktree(job)
        {
            self.worktree_notice(&e.to_string());
            return Control::Changed;
        }
        if let PendingAction::Tg(login @ Tg::Login { .. }) = action {
            return self.request_foreground(super::ForegroundRequest::Login(login));
        }
        self.jobs.result = None;
        self.jobs.gc_preview = None;
        self.jobs.toast = None;
        self.jobs.batch_warning = None;
        let completion = Completion::for_action(&action);
        self.jobs.running = Some((
            TaskRunner::start(action, self.root.clone(), self.offline, self.lang),
            completion,
        ));
        Control::Changed
    }

    pub(super) fn dismiss_toasts(&mut self) {
        self.flash = None;
        self.jobs.toast = None;
    }
    pub(super) fn jobs_open(&self) -> bool {
        self.jobs.running.is_some() || self.jobs.result.is_some()
    }
    pub(super) fn poll_jobs(&mut self) -> bool {
        if self.jobs.worktree_refresh_due && self.refresh_worktrees(None) {
            self.jobs.worktree_refresh_due = false;
            return true;
        }
        if let Some((runner, _)) = self.jobs.running.as_mut() {
            if let Some(result) = runner.poll()
                && let Some((_, action)) = self.jobs.running.take()
            {
                self.finish_job(action, result);
                self.notify_editor_changed();
            }
            return true;
        }
        if self.jobs.toast.as_ref().is_some_and(Toast::is_expired) {
            self.jobs.toast = None;
            return true;
        }
        false
    }
    fn finish_job(&mut self, action: Completion, result: TaskResult) {
        if let Completion::Worktree(job) = &action {
            let recovery = self.recover_worktree(job);
            self.invalidate_foreground_probes();
            let refreshed = self.refresh_worktrees(None);
            self.jobs.worktree_refresh_due = !refreshed;
            let failed = result.error.is_some() || recovery.is_err() || !refreshed;
            let mut summary = result
                .error
                .or_else(|| {
                    result
                        .payloads
                        .iter()
                        .find_map(|p| p["summary"].as_str().map(String::from))
                })
                .unwrap_or_else(|| "No worktree report".into());
            if let Err(e) = recovery {
                summary.push_str(&format!("; recovery: {e}"));
            }
            if !refreshed {
                summary.push_str("; inventory refresh queued");
            }
            self.jobs.toast = Some(Toast::new(
                repos::safe_text(&summary),
                if failed {
                    ToastKind::Warning
                } else {
                    ToastKind::Success
                },
                Duration::from_secs(8),
            ));
            return;
        }
        if matches!(&action, Completion::Deploy) {
            self.repos.invalidate_until_activated();
            // A Spot command can return exit-success with failed batch items.
            // Preserve the typed summary even on a later dispatch error.
            let has_summary = result
                .payloads
                .iter()
                .any(|p| p.get("deploy_summary").is_some());
            self.jobs.result = Some(if has_summary {
                ResultView::new(ResultKind::Deploy, &result.payloads, self.lang)
            } else {
                ResultView::error("", self.lang)
            });
            if result.error.is_some() {
                self.jobs.batch_warning = Some(self.lang.tr(
                    "Deployment incomplete. Earlier operations may have succeeded; no automatic retry.",
                    "Публикация не завершена. Часть операций могла выполниться; автоповтора нет.",
                ));
            } else {
                self.jobs.toast = Some(Toast::new(
                    self.lang
                        .tr("Staged packages deployed", "Выбранные пакеты опубликованы"),
                    ToastKind::Success,
                    Duration::from_secs(4),
                ));
            }
            return;
        }
        if matches!(&action, Completion::ProfileBatch) {
            self.repos.finish_profile_batch(result.error.is_none());
            if let Some(err) = result.error {
                let warning = self.lang.tr(
                    "Some changes may already have been applied. Refresh and review the package before trying again; the batch was not retried.",
                    "Часть изменений могла быть применена. Обновите пакет и проверьте его перед повторной попыткой; пакет операций не запускался повторно.",
                );
                self.jobs.batch_warning = Some(warning);
                self.jobs.result = Some(ResultView::error(&err, self.lang));
            } else {
                self.jobs.toast = Some(Toast::new(
                    self.lang.tr("Profile saved", "Профиль сохранён"),
                    ToastKind::Success,
                    Duration::from_secs(4),
                ));
            }
            return;
        }
        if result.error.is_none()
            && let Completion::Repo(a @ Repo::Publish(_)) = &action
        {
            self.repos.remember_publish(a);
        }
        // Even a failed sequence may have completed an earlier step.
        match &action {
            Completion::Repo(a) => {
                self.repos.resume_after_action(a.preferred_alias());
                if self.active == Screen::Network {
                    self.tg.reload();
                    self.tg.record_activity(None, result.error.is_none());
                }
            }
            Completion::Copy(plan) => {
                self.repos.resume_after_copy(plan);
                if result.payloads.iter().any(|p| p["copied"].is_array()) {
                    self.jobs.result = Some(ResultView::new(
                        ResultKind::Copy,
                        &result.payloads,
                        self.lang,
                    ));
                    if result.error.is_some() {
                        self.jobs.batch_warning = Some(self.lang.tr(
                            "Copy incomplete; review the destination before retrying.",
                            "Копирование не завершено. Проверьте назначение перед повтором.",
                        ));
                    }
                    return;
                }
            }
            Completion::Cache(kind) => {
                if *kind == ResultKind::Restore {
                    self.repos.invalidate_until_activated();
                    if self.active == Screen::Repos {
                        self.repos.activate();
                    }
                }
                self.open_cache();
            }
            Completion::ProfileBatch | Completion::Deploy | Completion::Worktree(_) => {}
            Completion::Network {
                alias,
                status,
                health,
            } => {
                self.tg
                    .record_activity(alias.as_deref(), result.error.is_none());
                if *status && let Some(alias) = alias {
                    let verdict = result
                        .payloads
                        .iter()
                        .find_map(|v| v.get("live_state"))
                        .and_then(|v| {
                            if v.get("Active").is_some() {
                                Some(true)
                            } else if v == "Revoked" {
                                Some(false)
                            } else {
                                None
                            }
                        });
                    self.tg.record_account_check(alias, verdict);
                }
                if *health {
                    for v in &result.payloads {
                        if let Some(row) = v.get("telegram_check")
                            && let Some(a) = row["account"].as_str()
                        {
                            self.tg.record_account_check(
                                a,
                                match row["verdict"].as_str() {
                                    Some("verified") => Some(true),
                                    Some("needs_login") => Some(false),
                                    _ => None,
                                },
                            );
                        }
                    }
                }
                self.tg.reload();
                self.repos.invalidate_until_activated();
            }
        }
        if let Some(err) = result.error {
            self.jobs.result = Some(ResultView::error(&err, self.lang));
            return;
        }
        if let Some(kind) = action.result_kind() {
            if let Completion::Repo(Repo::Gc(values)) = action {
                self.jobs.gc_preview = Some(values);
            }
            self.jobs.result = Some(ResultView::new(kind, &result.payloads, self.lang));
        } else {
            self.jobs.toast = Some(Toast::new(
                self.lang.tr("Operation complete", "Операция выполнена"),
                ToastKind::Success,
                Duration::from_secs(4),
            ));
        }
    }
    pub(super) fn job_mouse_focus(&self, pane: u8) -> Option<bool> {
        self.jobs.result.as_ref().map(|view| view.mouse_focus(pane))
    }
    pub(super) fn job_mouse_select(&mut self, pane: u8, index: usize) -> Option<bool> {
        self.jobs
            .result
            .as_mut()
            .map(|view| view.mouse_select(pane, index))
    }
    pub(super) fn job_mouse_gate(&mut self, prompt: u64, approve: bool) -> Control<AppEvent> {
        if let Some((runner, _)) = self.jobs.running.as_mut()
            && runner
                .gate
                .as_mut()
                .is_some_and(|gate| gate.mouse_action(prompt, approve))
        {
            runner.gate = None;
            return Control::Changed;
        }
        Control::Unchanged
    }

    pub(super) fn job_event(&mut self, event: &Event) -> Option<Control<AppEvent>> {
        if let Some((runner, _)) = &mut self.jobs.running {
            if let Event::Key(key) = event {
                runner.key(*key);
            }
            return Some(Control::Changed);
        }
        let result = self.jobs.result.as_mut()?;
        if let Event::Key(key) = event {
            let event = result.handle_key(*key);
            return Some(self.job_result_event(event));
        }
        Some(Control::Changed)
    }
    pub(super) fn job_mouse_danger(
        &mut self,
        prompt: u64,
        approve: bool,
    ) -> Option<Control<AppEvent>> {
        let result = self.jobs.result.as_mut()?;
        let event = result.mouse_danger(prompt, approve);
        Some(self.job_result_event(event))
    }
    fn job_result_event(&mut self, event: ResultEvent) -> Control<AppEvent> {
        match event {
            ResultEvent::Stay => {}
            ResultEvent::Close => {
                self.jobs.result = None;
                self.jobs.gc_preview = None;
                self.jobs.batch_warning = None;
            }
            ResultEvent::PruneGc(approved) => {
                if let Some(mut action) = self.jobs.gc_preview.take()
                    && action.target.repo == approved.repo
                {
                    action.values.insert("prune".into(), "true".into());
                    action.values.insert("dry_run".into(), "false".into());
                    action.values.insert("confirm".into(), "true".into());
                    action
                        .values
                        .insert("expected_plan".into(), approved.expected_plan);
                    return self.submit(PendingAction::Repo(Repo::Gc(action)));
                }
                self.jobs.result = Some(ResultView::error("", self.lang));
            }
        }
        Control::Changed
    }
    pub(super) fn draw_jobs_with_hits(
        &self,
        area: Rect,
        buf: &mut Buffer,
        hits: &mut crate::commands::tree::tui::ui::hit_map::HitMap,
    ) {
        if let Some((runner, _)) = &self.jobs.running {
            task_render::render_with_hits(area, buf, runner, &self.theme, self.lang, hits);
        } else if let Some(card) = &self.jobs.result {
            card.render_with_hits(area, buf, &self.theme, hits);
            if let Some(warning) = self.jobs.batch_warning {
                use ratatui_widgets::paragraph::{Paragraph, Wrap};
                let height = area.height.min(5);
                let warning_area = Rect::new(area.x, area.bottom() - height, area.width, height);
                hits.block(warning_area);
                ratatui_core::widgets::Widget::render(
                    Paragraph::new(warning)
                        .style(self.theme.panel())
                        .wrap(Wrap { trim: true }),
                    warning_area,
                    buf,
                );
            }
        } else if let Some(toast) = &self.jobs.toast
            && !toast.is_expired()
            && !area.is_empty()
        {
            hits.push(
                toast.pill(area),
                crate::commands::tree::tui::ui::hit_map::HitTarget::DismissToast,
            );
            toast.render(toast.pill(area), buf, &self.theme);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn failed_batch_warns_about_partial_execution_without_retrying() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = WorkspaceApp::new(Screen::Settings, None, tmp.path().into(), None, true);
        app.lang = UiLang::En;
        app.finish_job(
            Completion::ProfileBatch,
            TaskResult {
                payloads: vec![],
                error: Some("private error details".into()),
            },
        );
        assert!(app.jobs.running.is_none());
        assert!(app.jobs.toast.is_none());
        let area = Rect::new(0, 0, 100, 25);
        let mut buf = Buffer::empty(area);
        app.draw_jobs_with_hits(area, &mut buf, &mut Default::default());
        let rendered: String = buf.content.iter().map(|cell| cell.symbol()).collect();
        assert!(rendered.contains("Some changes may already have been applied"));
        assert!(rendered.contains("not retried"));
        assert!(!rendered.contains("private error details"));
    }

    #[test]
    fn login_is_the_only_foreground_executor() {
        let tmp = tempfile::tempdir().unwrap();
        let mut app = WorkspaceApp::new(Screen::Settings, None, tmp.path().into(), None, true);
        let login = Tg::Login {
            phone: false,
            alias: String::new(),
            storage: "auto".into(),
        };
        assert!(matches!(
            app.submit(PendingAction::Tg(login)),
            Control::Quit
        ));
        assert!(app.foreground.take().is_some() && app.jobs.running.is_none());
        let gc =
            super::repos::actions::ActionKind::Gc.pending(Default::default(), Default::default());
        assert!(matches!(
            app.submit(PendingAction::Repo(gc)),
            Control::Changed
        ));
        assert!(app.foreground.is_none() && app.jobs.running.is_some());
    }
}
