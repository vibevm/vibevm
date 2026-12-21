#![deny(unsafe_code)]
//! Reviewed push destination, controls and remote worker dispatch.
specmark::scope!(
    "spec://org.vibevm.core/vibevm/common/PROP-074#WORKTREE-PANELS-PLACES-BRANCHES-AND-SUBTREES"
);
use super::*;
use crate::commands::tree::tui::ui::system::{
    hint_bar::HintBar,
    modal::{Modal, ModalBlock, ModalKind, ModalLayout, ModalSpec},
    wrap::display,
};
use ratatui_core::{buffer::Buffer, layout::Rect, text::Span};
use ratatui_crossterm::crossterm::event::KeyCode as K;

use vibe_wt::git_client::{
    FetchOptions, PullOptions, PushPreview, PushRemoteOptions, fetch_remote, preview_push,
    pull_remote, push_remote,
};

pub(super) fn run_remote_command(root: &Path, command: Command) -> vibe_wt::WtResult<Reply> {
    let op = match &command {
        Command::RunFetch(_) => "Fetch",
        Command::RunPull(..) => "Pull",
        Command::RunPush(..) => "Push",
        _ => "Push preview",
    };
    Ok(execute_remote(root, command).unwrap_or_else(|e| {
        let server = remote_server(root).unwrap_or_else(|| "origin".into());
        Reply::RemoteFailed(format!(
            "{op} ({server}): {}",
            remote_reason(&e.to_string())
        ))
    }))
}
fn remote_server(root: &Path) -> Option<String> {
    let repo = vibe_wt::RepoContext::discover(root).ok()?;
    let branch = repo.git_checked(root, &["branch", "--show-current"]).ok()?;
    let name = repo
        .git_checked(
            root,
            &["config", "--get", &format!("branch.{branch}.remote")],
        )
        .unwrap_or_else(|_| "origin".into());
    let url = repo.git_checked(root, &["remote", "get-url", &name]).ok()?;
    Some(redact_remote_url(&url))
}
pub(super) fn remote_reason(error: &str) -> &'static str {
    let e = error.to_ascii_lowercase();
    let has = |terms: &[&str]| terms.iter().any(|t| e.contains(t));
    if has(&["offline"]) {
        "Offline. Connect and try again."
    } else if has(&["cancel"]) {
        "Operation cancelled."
    } else if has(&["stale info", "stale lease"]) {
        "Stale lease. Fetch and review the remote changes."
    } else if has(&["non-fast-forward", "fetch first", "[rejected]"]) {
        "Push rejected. Pull first, then push."
    } else if has(&[
        "authentication",
        "permission denied",
        "prompts disabled",
        "could not read username",
        "publickey",
        "error: 401",
        "error: 403",
    ]) {
        "Non-interactive authentication failed. Configure ssh-agent or a credential helper."
    } else if has(&[
        "not found",
        "does not appear to be a git repository",
        "error: 404",
    ]) {
        "Repository not found. Check the URL and access."
    } else if has(&[
        "timed out",
        "timeout",
        "resolve host",
        "could not resolve",
        "unreachable",
        "connect",
    ]) {
        "Server unreachable or timed out. Check your connection."
    } else if has(&["clean tracked"]) {
        "Commit or stash tracked changes first."
    } else if has(&["unknown remote"]) {
        "Remote not configured."
    } else {
        "Check the remote and local state. Fetch before retrying."
    }
}
pub(super) fn localized_notice(text: &str) -> String {
    if text == "Cancelling remote operation…" {
        return "Отмена сетевой операции…".into();
    }
    if text == "Worker disconnected" {
        return "Связь с обработчиком прервана".into();
    }
    if let Some(n) = text
        .strip_prefix("Pull stopped: ")
        .and_then(|s| s.strip_suffix(" conflicts"))
    {
        return format!("Получение остановлено, конфликтов: {n}");
    }
    for (prefix, ru) in [
        ("Pushed ", "Отправлено: "),
        ("Fetched ", "Получено: "),
        ("Pulled ", "Обновлено: "),
    ] {
        if let Some(dest) = text.strip_prefix(prefix) {
            return format!("{ru}{dest}");
        }
    }
    let Some((op, rest)) = text.split_once(" (") else {
        return text.into();
    };
    let op = match op {
        "Push preview" => "Просмотр отправки",
        "Push" => "Отправка",
        "Pull" => "Обновление",
        "Fetch" => "Получение",
        _ => return text.into(),
    };
    let Some((server, reason)) = rest.rsplit_once("): ") else {
        return text.into();
    };
    let reason = match reason {
        "Offline. Connect and try again." => "Нет сети. Подключитесь и повторите попытку.",
        "Operation cancelled." => "Операция отменена.",
        "Stale lease. Fetch and review the remote changes." => {
            "Сервер изменился. Получите и проверьте изменения."
        }
        "Push rejected. Pull first, then push." => "Отправка отклонена. Сначала обновите ветку.",
        "Non-interactive authentication failed. Configure ssh-agent or a credential helper." => {
            "Ошибка авторизации. Настройте ssh-agent или помощник для учётных данных."
        }
        "Repository not found. Check the URL and access." => {
            "Репозиторий не найден. Проверьте адрес и доступ."
        }
        "Server unreachable or timed out. Check your connection." => {
            "Сервер недоступен. Проверьте подключение."
        }
        "Commit or stash tracked changes first." => {
            "Сначала сохраните изменения в коммите или в stash."
        }
        "Remote not configured." => "Удалённый репозиторий не настроен.",
        "Check the remote and local state. Fetch before retrying." => {
            "Проверьте состояние репозитория и получите изменения перед повтором."
        }
        _ => reason,
    };
    format!("{op} ({server}): {reason}")
}
fn execute_remote(root: &Path, command: Command) -> vibe_wt::WtResult<Reply> {
    match command {
        Command::InspectPush => vibe_wt::git::audit::without_preview_writes(|| {
            let p = preview_push(root, &Default::default())?;
            let mut ahead = Vec::new();
            if let Some(oid) = p.expected_remote_oid.as_ref().filter(|_| p.behind > 0) {
                let repo = vibe_wt::RepoContext::discover(root)?;
                let range = format!("HEAD..{oid}");
                let log = repo.git_checked(
                    root,
                    &["log", "--format=%h%x1f%s", "-n", "20", &range, "--"],
                )?;
                for (id, subject) in log.lines().filter_map(|line| line.split_once("\x1f")) {
                    ahead.push((id.chars().take(7).collect(), clean_text(subject)));
                }
            }
            Ok(Reply::PushPreview(p, ahead))
        }),
        Command::RunPush(mut opts, cancel) => {
            opts.exec.cancel = Some(cancel);
            let r = push_remote(root, &opts)?;
            let dest = format!("{}/{}", r.remote, r.branch);
            Ok(Reply::RemoteDone(format!("Pushed {dest}")))
        }
        Command::RunFetch(cancel) => {
            let mut opts = FetchOptions::default();
            opts.exec.cancel = Some(cancel);
            let r = fetch_remote(root, &opts)?;
            Ok(Reply::RemoteDone(format!("Fetched {}", r.remote)))
        }
        Command::RunPull(mode, cancel) => {
            let mut opts = PullOptions {
                mode,
                ..Default::default()
            };
            opts.exec.cancel = Some(cancel);
            let r = pull_remote(root, &opts)?;
            Ok(if r.halted_conflict {
                Reply::PullConflict(format!(
                    "Pull stopped: {} conflicts",
                    r.conflict_paths.len()
                ))
            } else {
                Reply::RemoteDone(format!("Pulled {}/{}", r.remote, r.branch))
            })
        }
        _ => unreachable!(),
    }
}

pub(super) fn redact_remote_url(url: &str) -> String {
    let clean = clean_text(url);
    let url = clean.split(['?', '#']).next().unwrap_or_default();
    let (scheme, rest) = url.split_at(url.find("://").map_or(0, |i| i + 3));
    format!("{scheme}{}", rest.rsplit('@').next().unwrap_or_default())
}

pub(super) struct CommitPushModal {
    pub(super) preview: PushPreview,
    remote_ahead: Vec<(String, String)>,
    confirm: bool,
    allow_force: bool,
    scroll: u16,
}
impl CommitPushModal {
    pub(super) fn new(preview: PushPreview) -> Self {
        Self {
            preview,
            remote_ahead: Vec::new(),
            confirm: false,
            allow_force: false,
            scroll: 0,
        }
    }
    pub(super) fn with_remote_ahead(
        preview: PushPreview,
        remote_ahead: Vec<(String, String)>,
    ) -> Self {
        Self {
            remote_ahead,
            ..Self::new(preview)
        }
    }
    fn disabled(&self) -> Option<&'static str> {
        let p = &self.preview;
        if p.needs_force_with_lease && p.expected_remote_oid.is_none() {
            Some("Missing expected remote OID")
        } else if p.needs_force_with_lease && !self.allow_force {
            Some("Check the box to enable force push")
        } else if p.outgoing_commits.is_empty() && !p.needs_upstream {
            Some("Nothing to push")
        } else {
            None
        }
    }
    fn build_push_options(&self) -> Option<PushRemoteOptions> {
        let p = &self.preview;
        self.disabled().is_none().then(|| PushRemoteOptions {
            remote: Some(p.remote.clone()),
            force_with_lease: p.needs_force_with_lease,
            expected_remote_oid: p.expected_remote_oid.clone(),
            expected_branch: Some(p.branch.clone()),
            expected_local_oid: Some(p.local_oid.clone()),
            set_upstream: p.needs_upstream,
            ..Default::default()
        })
    }
    pub(super) fn draw(
        &self,
        area: Rect,
        buf: &mut Buffer,
        theme: &Theme,
        l: UiLang,
    ) -> ModalLayout {
        let p = &self.preview;
        let force = p.needs_force_with_lease;
        let dest = clean_text(&format!("{}/{}", p.remote, p.branch));
        let title = if force {
            l.tr(
                "DANGER ZONE · Force push with lease",
                "ОПАСНАЯ ЗОНА · Принудительная отправка",
            )
            .into()
        } else {
            format!("{} · {dest}", l.tr("Push", "Отправка"))
        };
        let to = format!(
            "{}: {dest}\n{}",
            l.tr("Destination", "Куда"),
            redact_remote_url(&p.remote_url)
        );
        let mut blocks = vec![ModalBlock::Paragraph(&to)];
        let mut lost;
        let check;
        if force {
            let n = p.behind;
            let remote = clean_text(&p.remote);
            lost = match l {
                UiLang::En => format!(
                    "{n} {} on {remote} will be lost:",
                    if n == 1 { "commit" } else { "commits" }
                ),
                UiLang::Ru => format!("Будет потеряно коммитов на {remote}: {n}"),
            };
            for (id, subject) in &self.remote_ahead {
                lost.push_str(&format!(
                    "{}{id} {}",
                    if n == 1 { " " } else { "\n  " },
                    clean_text(subject)
                ));
            }
            blocks.push(ModalBlock::Warning(&lost));
            check = format!(
                "[{}] {}",
                if self.allow_force { "x" } else { " " },
                l.tr(
                    "I understand this rewrites remote history",
                    "Я понимаю, что удалённая история будет переписана"
                )
            );
            blocks.push(ModalBlock::Paragraph(&check));
        }
        if let Some(reason) = self.disabled() {
            blocks.push(ModalBlock::Note(l.tr(
                reason,
                match reason {
                    "Missing expected remote OID" => "Неизвестен ожидаемый коммит сервера",
                    "Nothing to push" => "Нет изменений для отправки",
                    _ => "Для отправки установите флажок",
                },
            )));
        }
        if p.needs_upstream {
            blocks.push(ModalBlock::Note(
                l.tr("Will set upstream", "Будет настроено отслеживание ветки"),
            ));
        }
        let outgoing = p
            .outgoing_commits
            .iter()
            .map(|c| format!("{} {}", c.short_oid, clean_text(&c.subject)))
            .collect::<Vec<_>>()
            .join("\n");
        if !outgoing.is_empty() {
            blocks.push(ModalBlock::Heading(
                l.tr("Outgoing commits:", "Коммиты для отправки:"),
            ));
            blocks.push(ModalBlock::Paragraph(&outgoing));
        }
        let enabled = self.disabled().is_none();
        let mut hint_entries = render::hint_entries(if force {
            l.tr(
                "Space: acknowledge · Left/Right: choose · Enter: confirm · Esc: cancel",
                "Пробел: флажок · ←/→: выбор · Enter: подтвердить · Esc: отмена",
            )
        } else {
            l.tr(
                "Left/Right: choose · Enter: confirm · Esc: cancel",
                "←/→: выбор · Enter: подтвердить · Esc: отмена",
            )
        });
        HintBar::gate_submit(&mut hint_entries, "Enter", enabled);
        let spec = ModalSpec {
            kind: if force {
                ModalKind::Danger
            } else {
                ModalKind::Confirm
            },
            title: &title,
            blocks,
            buttons: vec![
                button(l.tr("Cancel", "Отмена"), false, true),
                button(
                    if force {
                        l.tr("Force push", "Отправить принудительно")
                    } else {
                        l.tr("Push", "Отправить")
                    },
                    force,
                    enabled,
                ),
            ],
            focused_button: self.confirm as usize,
            max_width: 88,
            max_height: u16::MAX,
            hint_entries,
        };
        Modal::paint_scrolled(area, &spec, self.scroll as usize, theme, buf)
    }
}
impl CommitScreenState {
    pub(super) fn reset_remote(&mut self) {
        self.remote_cancel.store(true, Ordering::Release);
        self.remote_cancel = Arc::default();
        self.remote_active = false;
        self.inspecting_push = false;
        self.push_after_commit = false;
        self.busy = false;
    }
    pub(super) fn refresh_remote(&mut self) {
        if let Some(root) = self.root.clone() {
            self.activate(root);
        }
    }
    pub(super) fn start_remote(&mut self, make: impl FnOnce(Arc<AtomicBool>) -> Command) {
        self.remote_cancel = Arc::new(AtomicBool::new(false));
        let command = make(self.remote_cancel.clone());
        self.inspecting_push = matches!(command, Command::InspectPush);
        self.remote_active = !self.inspecting_push;
        self.busy = true;
        self.enqueue(command);
    }
    pub(super) fn request_push_preview(&mut self, selector: bool, lang: UiLang) {
        if !self.refuse_mutation(selector, lang) {
            self.start_remote(|_| Command::InspectPush);
        }
    }
    pub(super) fn push_key(
        &mut self,
        mut modal: CommitPushModal,
        code: K,
        selector: bool,
        lang: UiLang,
    ) {
        match code {
            K::Esc => return self.refresh_remote(),
            K::Enter if !modal.confirm => return self.refresh_remote(),
            K::Right | K::Tab => modal.confirm = modal.disabled().is_none(),
            K::Left | K::BackTab => modal.confirm = false,
            K::Up => modal.scroll = modal.scroll.saturating_sub(1),
            K::Down
                if usize::from(modal.scroll)
                    < modal.preview.outgoing_commits.len() + modal.remote_ahead.len() + 3 =>
            {
                modal.scroll += 1
            }
            K::Char(' ') if modal.preview.needs_force_with_lease => {
                modal.allow_force ^= true;
                modal.confirm = false;
            }
            K::Enter if !self.refuse_mutation(selector, lang) => {
                if let Some(opts) = modal.build_push_options() {
                    return self.start_remote(|c| Command::RunPush(opts, c));
                }
            }
            _ => {}
        }
        self.overlay = Some(Overlay::PushPreview(modal));
    }
}

pub(super) fn button_lines(
    s: &CommitScreenState,
    width: u16,
    theme: &Theme,
    l: UiLang,
    key: &str,
    disabled: Option<&str>,
) -> Vec<Line<'static>> {
    let key = s.shortcut("commit", key);
    let mark = if s.amend_enabled() { "x" } else { " " };
    let amend = l.tr("Amend", "Дополнить последний");
    let action = if s.amend_enabled() {
        l.tr("Amend", "Дополнить")
    } else {
        l.tr("Commit", "Коммит")
    };
    let mut lines = vec![Line::raw(format!(
        "[{mark}] {amend} ({})",
        s.shortcut("amend", "Alt+M")
    ))];
    let style = |i| {
        if disabled.is_some() {
            theme.dim()
        } else if s.focus == CommitFocus::Buttons && s.commit_button == i {
            theme.row_selection()
        } else {
            theme.text()
        }
    };
    let unavailable = disabled.is_some() && theme.tier() == Tier::T0;
    let first = Span::styled(
        if unavailable {
            format!("({action}: {})", l.tr("unavailable", "недоступно"))
        } else {
            format!("[ {action} ({key}) ]")
        },
        style(0),
    );
    let mut second = format!("[ {} ]", l.tr("Commit and Push", "Коммит и отправка"));
    if unavailable {
        second = format!("({})", l.tr("Commit and Push", "Коммит и отправка"));
    }
    let first_w = first.width();
    let cols = width as usize;
    let hint = &format!(" ({})", s.shortcut("push", "Ctrl+Shift+K"));
    if s.ctrl_shift_k && first_w + 2 + Line::raw(&second).width() + hint.len() <= cols {
        second.push_str(hint);
    }
    let second = Span::styled(second, style(1));
    let second_w = second.width();
    let gap = if first_w + 4 + second_w <= cols {
        "    "
    } else {
        "  "
    };
    let total_w = first_w + gap.len() + second_w;
    let pad = |w| Span::raw(" ".repeat(cols.saturating_sub(w) / 2));
    lines.push(Line::raw(""));
    if total_w <= cols {
        lines.push(Line::from(vec![
            pad(total_w),
            first,
            Span::raw(gap),
            second,
        ]));
    } else {
        lines.push(Line::from(vec![pad(first_w), first]));
        lines.push(Line::from(vec![pad(second_w), second]));
    }
    let reason = if s.focus == CommitFocus::Diff {
        disabled
    } else {
        s.notice.as_deref().or(disabled)
    }
    .unwrap_or_default();
    let reason = display(
        &clean_text(&s.fitted_notice(reason, l, width)),
        theme.tier(),
    )
    .into_owned();
    if s.staging() && disabled.is_some() && s.notice.is_none() {
        lines.extend(
            crate::commands::tree::tui::ui::system::wrap::wrap_text(&reason, cols)
                .into_iter()
                .map(Line::raw),
        );
    } else {
        lines.push(Line::raw(reason));
    }
    lines
}

#[cfg(test)]
#[path = "tests_w2_buttons.rs"]
mod tests_w2_buttons;
